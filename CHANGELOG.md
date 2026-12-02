# Changelog

All notable changes to this project are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Each version says which XGI release it
mirrors; the README's "Versions and XGI" section has the table.

## [0.4.0] - unreleased

Mirrors XGI 1.1.

Call signatures now match XGI 1.1, checked by a new signature audit, the stats are XGI 1.1's own stats
package, ported over Rust kernels, `SimplicialComplex` is a subclass of `Hypergraph`, as in XGI, HIF covers
all three network classes, XGI's `convert` module is ported whole, with the constructors reading everything it
reads, the Hodge matrices, the adjacency tensor and the tensor (spectral) centralities are bound, every
generator of XGI 1.1 is in, and attributes are Python dicts holding the objects given, as in XGI. Several
changes break code written against 0.3.0, in Python (parameter names, the network stat methods, attribute
values) and in Rust (the edgelist, bipartite and incidence readers, `dual`, `chung_lu_hypergraph`
and the sampling helpers of `generators::rng`); they come first.

### Changed

- **The network properties take a DiHypergraph, as in XGI.** `num_edges_order`, `max_edge_order`, `is_uniform`,
  `is_possible_order`, `edge_neighborhood`, `degree_counts`, `degree_histogram`, `unique_edge_sizes`, `density`,
  `incidence_density` and `cut_to_order` raised `TypeError` for a `DiHypergraph`; they now run XGI's code over its
  stats and give XGI's answers, except that `max_edge_order` and `is_possible_order` count a directed edge's tail
  and head together, where XGI counts its two sides and gives 1 for every DiHypergraph (D69 reworded).
- **The drawing functions are XGI's code.** `draw`, `draw_nodes` and `draw_hyperedges` were the library's
  scene graph drawn with matplotlib (`draw_nodes` and `draw_hyperedges` were aliases of `draw`); they and the
  seven that were deferred now run XGI's `drawing/draw.py`, so each takes XGI's arguments, draws what XGI draws
  and returns XGI's `(ax, collections)` (D39 retired). The `mpl` extra brings networkx for the default layouts.
  Without matplotlib each raises `ImportError` naming the extra. `H.render()` is unchanged.
- **The matrices, Laplacians and spectral clustering are XGI's code.** `incidence_matrix`, `adjacency_matrix`,
  `intersection_profile`, `degree_matrix`, `clique_motif_matrix` and the three Laplacians run XGI's
  `linalg/hypergraph_matrix.py` and `laplacian_matrix.py` over the library's networks, with the incidence
  structure from the Rust core, so each matrix is XGI's: `int64` counts where they were `float64` (D36 retired),
  a `csc_array` intersection profile (D37 retired), and XGI's Laplacian entries bit for bit.
  `spectral_clustering` is XGI's code with a corrected k-means (D88): its labels are `numpy.int64`, its errors
  and its use of a seed are XGI's, and `communities.spectral._kmeans` exists. Rust callers keep the core's
  `linalg` and `communities`.
- **XGI's result types.** `katz_centrality` (and the stat) and `dynamical_assortativity` give `numpy.float64`;
  `single_source_shortest_path_length` gives `int` distances, with `numpy.inf` for a node not reached;
  `shortest_path_length` and `connected_components` are generators (D25 retired); `powerset` is an
  `itertools.chain` and takes `max_size=-1` (D24 retired). The assortativities are XGI's code.
- **The layouts are XGI's code.** `random_layout`, `pairwise_spring_layout`, `bipartite_spring_layout` and
  `circular_layout` were the core's own layouts; they and the six that were deferred now run XGI's
  `drawing/layout.py` over the library's networks, calling networkx's `spring_layout` and `kamada_kawai_layout`
  as XGI does, so a seed gives XGI's positions bit for bit, with XGI's array types. `k` and networkx's keyword
  arguments are accepted, and `bipartite_spring_layout` is force-directed (D21 retired). The force-directed
  layouts need the `networkx` extra and name it when it is missing; the others need numpy only. The Rust
  core's layouts are unchanged.
- **Attributes are Python dicts, as in XGI.** Node, edge and network attributes keep the objects given: a tuple
  stays a tuple, `nan` and `inf` stay floats, an `int` key stays an `int`, keys keep their order, and a set or
  any other object is stored (it raised `TypeError`). They were JSON values. `H.nodes[n]`, `H.edges[e]` and
  `H._net_attr` are the stored dicts, so `H.nodes[n]["c"] = "red"` sets the attribute; it was silently lost.
  `copy`, `dual`, `subhypergraph`, the constructors, `<<` and pickling copy the dicts deep or shallow as XGI does.
  `merge_duplicate_edges(merge_rule="union")` stores a set (it stored a list), and `cleanup(relabel=True)` stamps
  each node and edge with its old id under `"label"`, as `convert_labels_to_integers` does.
- **The simpliciality measures count subfaces instead of listing them**, so they are exact for edges of any
  size (XGI's enumeration does not finish past about 30 nodes) and agree with XGI bit for bit wherever XGI
  finishes. `simplicial_edit_distance(normalize=False)` returns the exact `int`, as XGI does (it returned a
  `float`). `mean_face_edit_distance` and `face_edit_simpliciality` of a network with no face to measure
  return the `int`s 0 and 1, as XGI does, and so do the local stats.
- **A network keeps its views, and a view its stats**, as XGI does: `H.nodes is H.nodes` and
  `H.nodes.degree is H.nodes.degree` (each access made a new one). A stat is lazy, so a kept one still reads the
  network as it is. A view has a `__dict__`, which holds its stats. Networks and views take weak references,
  as XGI's do (`weakref.ref(H)` raised `TypeError`).
- **`equal`, `H == H2` and `convert_labels_to_integers` are XGI's code**, ported in Python. They compare and
  copy the Python objects. `convert_labels_to_integers` works on `SimplicialComplex` and `DiHypergraph` too.
- **A keyword attribute must be named by a `str`**: `H.add_node(1, **{2: "x"})` raises
  `TypeError("keywords must be strings")`, as Python does for XGI's methods.
- **The dict form of `add_edges_from` ignores the keyword attributes**, as XGI does: `H.add_edges_from({"e": [1,
  2]}, w=1)` gives edge `"e"` no attributes.
- **`set_edge_attributes(values, name)` reads any object with `items()` as a mapping**, as XGI does; nodes still
  need a `dict`.
- **`H[key]` for a key that is not set** raises `XGIError("This attribute has not been set.")`, XGI 1.1's message,
  and takes any hashable key.
- **Parameter names follow XGI.** Python functions name the network `H` (it was `h` in 58 of them), and
  `equal` takes `H1`/`H2`, `from_bipartite_graph` `G`, `random_simplicial_complex` `N`, `get_network_type` `H`.
  Methods: `add_node(node)`, `remove_edge(idx)`, `double_edge_swap(n_id1, n_id2, e_id1, e_id2)`,
  `edges.lookup(neighbors)`, `has_simplex(simplex)`, `remove_simplex_ids_from(ebunch)`. A call by the old keyword
  raises `TypeError`.
- **`random_layout(H, center=None, seed=None)`**: `center` comes before `seed`, as in XGI, so a positional seed
  (`random_layout(H, 42)`) is now read as a center.
- **Re-calling a stat replaces its arguments**, as XGI's `IDStat.__call__` does: `H.nodes.degree(order=1)(weight=
  "w")` has `order=None`.
- **Stats are XGI's stats package.** `H.nodes.degree` and every other stat is a `hypergraph_rs.stats.NodeStat`,
  `EdgeStat`, `DiNodeStat` or `DiEdgeStat`, ported from XGI 1.1 with its docstrings; the numerics run in Rust. A
  stat is lazy: it reads the network each time it is evaluated, and a bad argument raises at evaluation, with
  XGI's exception. The native `NodeStat`, `EdgeStat`, `DiStat` and `DiNodeAttrStat` classes of
  `hypergraph_rs._hypergraph_rs_core` are gone.
- **A network's stats are XGI's proxy.** `Hypergraph` and `DiHypergraph` no longer have `degree`, `size`, `order`,
  `pos`, `in_degree`, `out_degree` and the other stat methods; `H.<stat>` is any stat of `H.nodes` or `H.edges`,
  as a function `f(node=None, *args, **kwargs)`, as in XGI. The first positional argument is now a node or edge:
  `H.degree(1)` is node 1's degree (it was the degree counting edges of order 1), `H.size(0)` edge 0's size.
  Pass parameters by keyword: `H.degree(order=1)`.
- **`filterby` with a name that is not a stat** raises `AttributeError('Statistic with name "x" not found')`. It
  filtered on the node attribute `x`.
- **`H.edges.attrs` is a stat**, not a method: `H.edges.attrs.asdict()` gives each edge's attribute dict, and
  `H.edges.attrs("color", missing=0)` one attribute.
- **Edgelist readers follow XGI's line rules.** A line holding only a newline is an empty edge; with a
  delimiter, entries are split literally (`"1, 2"` gives `"1"` and `" 2"`), and a multi-character delimiter is
  one separator. `comments=None` keeps every character.
- In Rust, the edgelist, bipartite and incidence readers take `delimiter: Option<&str>` and
  `comments: Option<&str>` (they took `Option<char>` and `&str`), writers take `delimiter: &str`, and paths are
  `impl AsRef<Path>`. `read_incidence_matrix` takes `comments`.
- **`SimplicialComplex` is a subclass of `Hypergraph`**, as in XGI: `isinstance(S, Hypergraph)` is `True`.
  `S.nodes` and `S.edges` are the hypergraph views, with every stat, `attrs` and `filterby`; `SCNodeView` and
  `SCEdgeView` are gone, and `S.edges.members(e)` is a frozenset. Every `Hypergraph` method is inherited
  (`remove_node`, `cleanup`, `set_node_attributes`, `==` and 40-odd more), and the edge editors (`add_edge`,
  `add_edges_from`, `add_weighted_edges_from`, `remove_edge`, `remove_edges_from`, `add_node_to_edge`,
  `remove_node_from_edge`, `double_edge_swap`, `merge_duplicate_edges`) raise `XGIError`.
- **Simplex and face ids are XGI's.** `add_simplices_from` and the constructor number every simplex given before
  any face, and add the faces in the order of XGI's own set of them; `add_simplex` and `close` follow XGI's
  order too. `SimplicialComplex([[1, 2, 3], [3, 4]])` gives `{3, 4}` the id 1 (it was 4). With string nodes the
  face order follows `PYTHONHASHSEED`, in both libraries.
- **`SimplicialComplex(H)`** keeps H's edge ids, edge and node attributes, isolated nodes and network attributes.
  It renumbered the edges and dropped the rest.
- **`dual()` maps an isolated node to an empty edge**, in Rust and Python, so the dual of the dual is the
  hypergraph again. It dropped the node.
- In Rust, `SimplicialComplex::add_simplices_from` numbers the simplices given before their faces, as XGI does.
  It added each simplex's faces right after it.
- **`H.dual()` orders its nodes as XGI does**: the dual's nodes, and each dual edge's members, come in the order
  of each node's memberships as a Python set. In Rust, `Hypergraph::dual` takes each node's memberships in edge
  order (it took them in the order they were made), and `Hypergraph::dual_by` takes the order from the caller.
- **HIF is read and written in Python**, ported from XGI 1.1: `write_hif` writes a `SimplicialComplex` as
  `"asc"` (it wrote `"undirected"`) and a `DiHypergraph` as `"directed"` (it raised `TypeError`), and `read_hif`
  reads all three types and keeps each id's JSON type (a `str` id that looked like an integer came back as an
  `int`). The node and edge records come in the network's order (D61). In Rust, `readwrite::to_hif_dict` and
  `from_hif_dict` are unchanged; the binding no longer uses them.
- **Missing-id errors are worded as XGI words them**, with the id as `str()` prints it: `H.nodes[x]` raises
  `IDNotFound("The ID x is not in this view")`, `members(x)` `'ID "x" not in this view'`, `H.nodes([x])`
  `"IDs {'x'} not in the hypergraph"`, `remove_node(x)` `"ID x not found"`; a `str` id was quoted with `repr()`.
- **The node and edge views are a `Mapping` and a `Set`**, as XGI's `IDView` is. `==` compares ids and
  attributes, so `H.nodes == {1: {}, 2: {}}` holds and `H.nodes == {1, 2}` does not; it compared ids. `&`, `|`,
  `-` and `^` return a view of the network over the ids they give, in the network's order, and raise
  `IDNotFound` for an id the network does not hold; they returned sets. A view is unhashable.
- **The constructors refuse what XGI refuses with XGI's message**: `Hypergraph(1)` raises
  `XGIError("Input data has unsupported type.")` (it said `"could not interpret data as a hypergraph"`), and
  `SimplicialComplex` of an incidence matrix XGI's `"Not implemented: ..."`.
- **`cut_to_order` is XGI's code**: a `SimplicialComplex` gives a `SimplicialComplex` (it gave a `Hypergraph`),
  an order above the largest raises `XGIError("The order must be less than or equal to 2")`, and an empty network
  `TypeError`, as in XGI (it raised `XGIError`).
- The divergence register has 69 entries. New: D45 to D48 (writer member order, empty lines with a delimiter,
  incidence-matrix isolated nodes and cell format), D50 to D53 (a weighted degree is correctly rounded, Katz
  centrality of a network of singleton edges is 0, a stat name must name a stat function, a falsy weight is an
  attribute name), D54 to D60 (a simplicial complex stays closed when an error stops a bunch part-way,
  `SimplicialComplex(H)` keeps H's network attributes, `remove_node_from_edge` and `double_edge_swap` are
  refused on a complex, `dual`, `subhypergraph` and `largest_connected_hypergraph` of a complex work,
  `remove_simplex_ids_from` checks every id first, a repeated node gives no singleton face, an empty first
  simplex is skipped), D61 to D65 (HIF records in the network's order, `geometric` checks p and is exact for
  a small p, an unknown HIF network type raises `XGIError`, `add_edges_from` keeps the counter past every id, an
  edge id `float()` refuses is accepted), D66 to D69 (the `to_*` functions return what they fill, a complex
  read from a DataFrame keeps the edge ids, `to_dihypergraph` of a list makes a `DiHypergraph`, `max_edge_order`
  and `cut_to_order` count a directed edge's tail and head together), D70 to D77 (the tensor centralities, listed under Added), D78 to
  D84 (a block of probability 1 in the uniform SBM, `node_swap` in place, the Chung-Lu and DCSBM skip, tiny
  probabilities and large candidate counts, `shuffle_hyperedges` redraws a repeated edge, Chung-Lu's degenerate
  sequences, an edge size of 0), D85 (`density` with more possible edges than a float holds), D86 (with
  `min_size=0` the empty set is a missing subface once), D87 (a barycenter layout's phantom node never takes a
  node's id), D88 (spectral clustering's k-means is Lloyd's algorithm), D89 (`load_hypergraphx_data` checks
  certificates), D90 (a hypergraphx edge id of 0 is kept), D91 (`maximal` with an empty edge), D92 (the connected functions
  take a DiHypergraph), D93 (`subhypergraph` of a DiHypergraph), D94 (`is_possible_order` of a network with no
  nodes), D95 (`uniform_configuration_model` leaves `k` as given and refuses a degree that is no count), D96
  (attribute dicts are plain dicts, not XGI's id dicts), D97 (a bunch whose first item fits no format) and D98
  (the view classes' constructor, and views and stats pickle). D1-ripple (measured again on XGI's
  Laplacian code), D5 (now all
  three classes and `to_bipartite_pandas_dataframe`), D27 (only the outer dicts of `_node`, `_edge`,
  `_node_attr` and `_edge_attr` are live mappings over the network, listed under Fixed), D41, D47 (now `from_incidence_matrix` and the
  constructors), D43 (the generators ported in Python draw from numpy, and it names every seeded function bound from Rust,
  `random_edge_shuffle` among them), D50 (the total is a Python `float`), D55
  (now `to_simplicial_complex`) and D64 (now `from_hyperedge_dict`) are
  reworded, and so are D40 (the directed views' `neighbors`, `lookup`, `duplicate_groups` and `duplicates`,
  listed under Added) and D7 (`None` is refused as XGI refuses it, and an edge refused is not added at all,
  listed under Fixed). D19, D41, D52, D55, D75 and D84 are reclassified as XGI bugs by a review of every entry
  that was not one. D2 (missing ids quoted with `repr`), D3 and D4 (which edge ids advance the counter), D20, D21
  (`bipartite_spring_layout`), D22, D23, D31 and D33 (the attribute store), D24, D25, D36 and D37 (result types), D39 (the drawing functions),
  D26, D28 (stat caching), D29 and D38 (subclassing), D30 (the configuration model) and REV-1 and REV-2 (the
  order of empty edges) are retired, and D49 (stat arguments bound eagerly) came and went within 0.4.0. The
  evidence is in `docs/superpowers/specs/evidence/` `2026-11-30-signature-parity.md`,
  `2026-11-30-stats-parity.md`, `2026-12-01-simplicial-parity.md`, `2026-12-01-hif-and-utils-parity.md`,
  `2026-12-01-convert-parity.md`, `2026-12-01-linalg-centrality-parity.md`, `2026-12-01-generators-parity.md`,
  `2026-12-01-combinatorics-overflow.md`, `2026-12-01-attribute-store.md`, `2026-12-01-stat-caching.md`,
  `2026-12-01-simpliciality-exact.md`, `2026-12-01-layout-parity.md`, `2026-12-01-return-types-parity.md`, `2026-12-01-drawing-parity.md`,
  `2026-12-01-online-loaders-parity.md`, `2026-12-02-view-queries-parity.md`,
  `2026-12-02-directed-connectivity-parity.md`, `2026-12-02-id-validation-parity.md`,
  `2026-12-02-doc-examples-parity.md`, `2026-12-02-register-review.md` and `2026-12-02-internal-dicts.md`.
- **`uniform_configuration_model` returns a `Result`** in Rust and runs XGI's algorithm (listed under Fixed):
  an edge size of 0 is `GeneratorError::InvalidParameter`, as are more degrees to raise than nodes and degrees
  whose stubs do not fit in memory.
- **`chung_lu_hypergraph` returns a `Result`** in Rust and refuses a negative, NaN or infinite degree or size
  with `GeneratorError::InvalidParameter`; Python raises `ValueError` (D83).
- **`generators::rng` counts in `u128`.** `geometric` returns a `u128`, `index_to_edge_comb` and
  `index_to_edge_prod` take a `u128` index, and `comb_u128` gives an exact binomial or `None`, so a sampler can
  index more than 2^64 candidates (D81). `comb` still saturates at `u64::MAX`.
- **`uniform_erdos_renyi_model` with an edge size of 0** raises (D84).
- **The local simpliciality stats cost each node's neighborhood, not the whole network.**
  `local_simplicial_fraction`, `local_edit_simpliciality` and `local_face_edit_simpliciality` built each node's
  local subhypergraph with a pass over every node and edge; they now build it from the neighborhood's own edges,
  in the same order, so the values are unchanged bit for bit. On 3,000 random edges over 3,000 nodes each takes
  about 0.1 s, where it took 5.3 s (XGI takes 0.3 s on 500).
- **The scene-graph layouts look up member positions through an index.** `spring_layout`,
  `hyperedge_aware_layout`, `bipartite_layout` and `radial_layout` (and `H.render()`) scanned the node list for
  each member of each hyperedge; the positions they return are unchanged.
- **Dependency floors are honest.** The lowest versions `Cargo.toml` allowed did not resolve, build or pass
  the tests. The floors are now `indexmap` 2.13, `serde` 1.0.228, `serde_json` 1.0.85, `thiserror` 2.0.12 and
  `sprs` 0.11.4. With the newest versions, which Cargo picks by default, nothing changes. CI now builds and
  tests the crate at the lowest versions the requirements allow.

### Added

- **The connected functions and `subhypergraph` take a DiHypergraph.** `is_connected`, `connected_components`,
  `number_connected_components`, `largest_connected_component`, `node_connected_component` and
  `largest_connected_hypergraph` refused a DiHypergraph; they run XGI's search over `D.nodes.neighbors`, so the
  components are the weakly connected ones, where XGI's raise `IDNotFound` (D92). `subhypergraph(D, ...)`
  keeps each edge by its tail and head, where XGI's raises `ValueError` (D93).
- **`neighbors`, `lookup`, `duplicate_groups` and `duplicates` on `DiHypergraph.nodes` and `.edges`**, which
  the directed views lacked. `neighbors` and `lookup` read a node's edges and an edge's nodes tail and head
  together; two edges are duplicates when their tails and their heads agree, two nodes when their in-edges and
  their out-edges do. XGI's, inherited from the undirected views, read each id's `{"in", "out"}` record as its
  members and are wrong on every directed network (D40 reworded). In Rust, `DiHypergraph` gains
  `node_neighbors`, `edge_neighbors`, `node_lookup`, `edge_lookup`, `node_duplicate_groups` and
  `edge_duplicate_groups`.
- **The online data loaders**: `load_xgi_data`, `download_xgi_data`, `load_ahorn_data`, `load_bigg_data`,
  `load_hypergraphx_data`, `request_from_url` and `request_from_url_cached`, which were deferred stubs, are XGI's
  code (`readwrite/*_data.py`, `utils/utilities.py`). They request with `requests`, an optional `online` extra;
  without it each raises `ImportError` naming the extra. `load_hypergraphx_data` checks the server's certificate,
  which XGI does not (D89), and keeps an edge id of 0, which XGI replaces (D90).
- **`draw_simplices`, `draw_node_labels`, `draw_hyperedge_labels`, `draw_multilayer`, `draw_bipartite`,
  `draw_undirected_dyads` and `draw_directed_dyads`**, which were deferred stubs.
- **`degree_assortativity(exact=False)`**, XGI's default, which raised `NotImplementedError`, and
  `algorithms.assortativity._choose_degrees`.
- **`barycenter_spring_layout`, `weighted_barycenter_spring_layout`, `barycenter_kamada_kawai_layout`,
  `pca_transform`, `spiral_layout` and `edge_positions_from_barycenters`**, which were deferred stubs.
- **`hypergraph_rs.skill`, an agent skill**, as XGI 1.1 ships `xgi.skill`: `SKILL.md` teaches an AI coding
  assistant the library (XGI's skill, adapted, with where the library differs from XGI and how to read the
  divergence register from Python), and `SKILL_DIR` and `SKILL_FILE` locate it. Every Python snippet in it
  runs in the test suite (`tests/test_skill.py`), and the release wheel is checked to hold it.
- **The view classes take XGI's constructor, and views and stats pickle and copy.** `NodeView(H, bunch=None)`,
  `EdgeView`, `DiNodeView` and `DiEdgeView` (in `hypergraph_rs.core.views`, as in XGI) could not be called; they
  now make XGI's view, in the bunch's order. A view or a stat pickles, copies and deep-copies, and a view copied
  with its network is the copy's own view; XGI's raise `KeyError('_id_kind')`. An id the network does not hold
  raises `IDNotFound` and a repeated id is held once, where XGI keeps both (D98). A filter of a view made this
  way lists its ids in the network's order, as XGI's `from_view` does.
- **`help()` shows XGI's docstrings for the functions and methods bound from Rust.** The 97 public functions
  and methods written in Rust (the network classes' methods, the generators, the readers and writers and the
  rest) had one-line notes for docstrings; each now carries XGI 1.1's docstring, with its parameters and
  examples, followed by the register entries that name it. `tools/xgi_docstrings.py` writes them to
  `crates/hypergraph-rs-python/xgi-docs/` from the installed XGI, and `tests/test_xgi_docstrings.py` checks
  that they are current and that the library shows them.
- **XGI's documentation examples run as tests.** Every `>>>` example in XGI 1.1's docstrings (645 in 116
  docstrings) runs against the library with `import xgi` read as `import hypergraph_rs as xgi`
  (`tests/ported/test_xgi_doc_examples_differential.py`). 644 print what XGI documents; the other is the
  network after `random_edge_shuffle(seed=42)`, which follows the library's own random stream (D43).
- **XGI's module paths.** Every module of XGI 1.1's package tree now exists at the same path
  under `hypergraph_rs` (`hypergraph_rs.core.hypergraph`, `hypergraph_rs.algorithms.connected`,
  `hypergraph_rs.readwrite.edgelist`, `hypergraph_rs.drawing.layout` and 19 more), with XGI's `__all__` and the
  package's own objects, so code that imports from XGI's submodules runs unchanged. The modules that existed with
  part of XGI's names (`algorithms.properties`, `generators.random` and five more) now have all of them. Also
  ported: `core.views.IDView` (the views are registered with it, so `isinstance(H.nodes, IDView)` holds),
  `algorithms.centrality.apply`, `readwrite.edgelist.generate_edgelist`,
  `readwrite.bipartite.generate_bipartite_edgelist` and `utils.crest_r`.
- **`algorithms::simpliciality::missing_subface_count`** in Rust gives the number of missing subfaces as an
  exact `BigUint` (re-exported there; the `algorithms` feature now depends on `num-bigint`).
- **`hypergraph_rs.utils.trie.Trie`** (also `hypergraph_rs.utils.Trie`) and the module
  `hypergraph_rs.algorithms.simpliciality` with XGI's private helpers (`_is_simplex`, `_count_simplices`,
  `_count_missing_subfaces` and the rest), ported as is. XGI's whole `test_simpliciality.py` now runs.
- **`Hypergraph::try_map_attrs` and `DiHypergraph::try_map_attrs`** in Rust copy a network into other attribute
  types (or fail with the first error), keeping the slots, the id order, the edge counter and the frozen state.
  `normalized_hypergraph_laplacian_by` takes the edge weights from a function. `spectral_clustering`,
  `communities::normalized_laplacian`, the `to_*` converters of `convert`, `complement` and
  `write_incidence_matrix_to` take a network of any attribute types.
- **`Hypergraph::attrs` and `DiHypergraph::attrs`** in Rust visit every node's and edge's attributes without
  allocating.
- `create_using` (and `default`) on `empty_hypergraph`, `trivial_hypergraph`, `from_hyperedge_list` (with
  `max_order`), `from_hyperedge_dict`, the edgelist and bipartite parsers and readers, and
  `read_incidence_matrix`: an instance is cleared and filled, a class is called.
- File arguments take `str`, `bytes`, `os.PathLike` or a file object. Readers and writers take `encoding`;
  writers take xopen's `compresslevel`, `format` and `threads`, and write gzip, bzip2, xz or zstd by extension or
  `format=`; readers decompress by extension or by the first bytes. `write_hif` takes the same keywords.
- `Hypergraph.clear(remove_net_attr=True)` and `DiHypergraph.clear`; `SimplicialComplex.nodes(bunch)`;
  `nodes.neighbors(n, s=1)`.
- In Rust, `read_*_from(impl Read)` and `write_*_to(impl Write)` for the edgelist, bipartite and incidence
  formats, `parse_incidence_matrix`, and `readwrite::lines_of`.
- A signature audit (`tools/audit_signatures.py`, `compat/signature_gaps.toml`): every parameter name, position
  and default of the bound functions, constructors and methods against XGI's, strict both ways.
- **Stat reductions and conversions**: `max`, `min`, `sum`, `mean`, `median`, `mode`, `std`, `var`, `moment`,
  `argmin`, `argmax`, `argsort`, `unique`, `aspandas` and `ashist` (with `plot`), and `xgi.hist`.
- **Multi-stats**: `H.nodes.multi([...])` and the same on the other views, with `asdict` and `aslist` (`inner`,
  `transpose`), `asnumpy`, `aspandas` and `ashist`.
- **User-defined stats**: `nodestat_func`, `edgestat_func`, `dinodestat_func`, `diedgestat_func`,
  `dispatch_stat` and `dispatch_many_stats`. A registered function is reachable from the view, the network and
  `filterby`.
- `H.nodes.katz_centrality`; on the directed views, `attrs`, `ids`, `multi`, `filterby` on any stat and
  `filterby_attr`.
- In Rust, `DiHypergraph::node_attrs_mut` and `edge_attrs_mut`, as `Hypergraph` has.
- `largest_connected_hypergraph(H, in_place=False)`, which was deferred: a network of H's class with H's network
  attributes, not frozen. In Rust, `algorithms::connected::largest_connected_hypergraph` and
  `induced_subhypergraph` (`subhypergraph`, not frozen).
- In Rust, the operations a simplicial complex is built from, as free functions on a plain `Hypergraph` in
  `core::simplicialcomplex`: `subfaces`, `faces_up_to`, `has_simplex`, `add_simplex`,
  `add_simplex_without_faces`, `add_faces`, `close`, `remove_simplex_id` and `remove_simplex_ids_from`. Each
  keeps a hypergraph closed under faces closed and returns the ids it added or removed; they keep the members in
  the order given, where the `SimplicialComplex` methods sort them. `SimplicialComplex::as_hypergraph` and
  `into_hypergraph`.
- `tests/ported/test_simplicial_differential.py` compares `SimplicialComplex` with XGI 1.1 on random complexes
  built every way XGI allows, and subclassing, pickling and network attributes on every class.
- `to_hif_dict`, `from_hif_dict`, `write_hif_collection` and `read_hif_collection`, which were deferred, for all
  three classes. `Hypergraph.update(edges=None, nodes=None)`, `utils.update_uid_counter(H, idx)` and
  `utils.geometric(p, rng=None)` (D62), which were deferred; `utils.IDDict` is XGI's.
- `repr` and `str` on every node and edge view: `NodeView((1, 2))` and `[1, 2]`, as in XGI.
- `tests/ported/test_hif_and_utils_differential.py` compares HIF (dicts, files, compressed files, collections),
  `update`, `update_uid_counter`, `geometric`, the view `repr`, `dual`, edge ids and the automatic ids after them,
  the edgelist readers and every missing-id error with XGI 1.1.
- **XGI's `convert` module, which was deferred**, ported from XGI 1.1 over the network classes:
  `to_hypergraph`, `to_dihypergraph`, `to_simplicial_complex` (D66, D68), `from_incidence_matrix` and
  `to_incidence_matrix`, `to_line_graph`, `to_encapsulation_dag` and `empirical_subsets_filter`,
  `from_simplex_dict`, `from_max_simplices` and `k_skeleton`, `from_bipartite_pandas_dataframe` and
  `to_bipartite_pandas_dataframe` (D67). `from_incidence_matrix` reads the matrix by value in index order, so a
  row of zeros is an isolated node, a zero entry is no incidence, and it inverts `incidence_matrix` (D47).
  `empty_dihypergraph` and `empty_simplicial_complex`, which were deferred.
- **The constructors read what the `to_*` functions read**: `Hypergraph(D)` for a `DiHypergraph` (each edge the
  union of its tail and head), `Hypergraph(I)` for an incidence matrix (numpy or scipy.sparse), and
  `Hypergraph(df)` and `SimplicialComplex(df)` for a pandas DataFrame.
- **The extras `pandas` and `networkx`.** The core install is still numpy and scipy; the functions that need
  pandas or networkx raise `XGIError` naming it when it is missing.
- `keys`, `items`, `values`, `get`, `isdisjoint` and the set comparisons on every node and edge view.
- `tests/ported/test_convert_differential.py` compares every conversion, every constructor input, the empty
  constructors and the views' `Mapping` and `Set` methods with XGI 1.1.
- **XGI's linear algebra and tensor centralities, which were deferred**, computed in Rust: `boundary_matrix` and
  `hodge_laplacian` (`linalg::hodge`), `adjacency_tensor` (D75), `utils.tensor.pairwise_incidence`, `ttsv1`,
  `ttsv2` (D70) and `banerjee_coeff` (D72) (`utils::tensor`), and `h_eigenvector_centrality`,
  `z_eigenvector_centrality`, `uniform_h_eigenvector_centrality` (D76), `node_edge_centrality` and
  `line_vector_centrality` (D77) (`algorithms::centrality`). They draw XGI's random start from `seed` and warn as
  XGI warns; a network of one node scores 1 (D73) and `max_iter=0` returns the start (D74). `find_triangles` and
  `binomial_sequence`, which were deferred, are XGI's Python.
- **XGI's remaining generators, which were deferred**, as XGI's Python over the library's classes, drawing from
  numpy as XGI does, so the same seed gives XGI's network: `uniform_stochastic_block_model` (D78),
  `uniform_planted_partition_model`, `degree_corrected_stochastic_block_model_hypergraph` (D80),
  `shuffle_hyperedges` (D82), `node_swap` (D79), `flag_complex`, `flag_complex_d2`, `random_flag_complex` and
  `random_flag_complex_d2`. The flag complexes need networkx, the `networkx` extra.
- `utils::combinatorics`: `binomial_u128`, exact or `None`, and `Scaled`, a count past `u128` and past `f64`'s
  range. `tests/ported/test_density_differential.py` compares `density` with exact rationals and with XGI 1.1.
- `tests/ported/test_generators_differential.py` compares those generators with XGI 1.1 draw for draw, and
  Chung-Lu, the DCSBM and the uniform SBM with the probabilities of their models.
- The stats `H.nodes.h_eigenvector_centrality`, `H.nodes.z_eigenvector_centrality` and
  `H.nodes.node_edge_centrality`, and `H.edges.node_edge_centrality`.
- `tests/ported/test_linalg_centrality_differential.py` compares the Hodge matrices, the adjacency tensor, the
  tensor products and every centrality with XGI 1.1, and the tensor products with the Banerjee tensor built entry
  by entry.
- `tests/ported/test_stats_differential.py` compares every built-in stat with XGI 1.1 on random hypergraphs and
  directed hypergraphs: values and their types, reductions, names, multi-stats, `filterby`.
- A stress layout in `geometry`: `stress_layout` (from a `Hypergraph`, with a length for each
  membership) and `incidence_stress_layout` (from plain ids). Nodes and hyperedges are placed on
  the plane so that the distance between any two is as close as it can be to their distance along
  memberships, by stress majorization from a pivot MDS start. `StressLayout` carries the places
  and a `StressReport`: the stress, the root mean square relative error of the drawn distances,
  the largest gradient left, the sweeps, whether it converged, and the number of joined parts.
  Parts that no chain of memberships joins are laid out alone and set in rows, `gap` apart.
  `StressParams` holds the tolerance, the most sweeps, the gap and the most vertices a part may
  have (`DEFAULT_TOLERANCE`, `DEFAULT_MAX_SWEEPS`, `DEFAULT_MAX_VERTICES`). The same input gives
  the same bits on every machine. `GeometryError` gains `DuplicateId`, `UnknownNode`,
  `DuplicateMember`, `BadLength` and `TooManyVertices`.
- A topology crate, `hypergraph-rs-topology` (not published), with `TopologyPlugin`: each
  frame is laid out by `geometry::stress_layout` and the fit sent as `TopologySolved`; a new
  layout is turned to face the last by a rigid motion (`rigid_fit`); Rapier bodies are pulled to
  their places and set exactly on them at rest; lenses: a frame names the `Measure`s its
  memberships carry (`MemberFrame::weights`), and `ShowLens` lays the view out by one of
  them, the others measured ahead in the background; membranes, pulses, and a pointer that
  picks, drags and flings; the `topology` and `bench` examples. `mise run rust:topology`
  checks it, with and without its `deterministic` feature.

### Fixed

- **`H._edge`, `H._node`, `H._node_attr` and `H._edge_attr` are live mappings over the network.** Each was a
  dict rebuilt on every access, so `H._edge[e]` cost the whole network (3.4 ms per lookup on 4,000 edges; now
  1.6 µs) and a write to one was lost. A lookup reads one id with `IDDict`'s errors, and a write goes through
  the network's methods and keeps it consistent: `H._edge[e] = members` adds or changes an edge in place,
  `H._node[n] = edges` sets a node's memberships, `del` removes the node or edge, and `H._node_attr[n] = d`
  makes `d` the attribute dict. XGI's `test_iddict` and `test_cleanup_empties` pass. They are mappings, not
  dicts, and a copy is a plain dict (D27 reworded). The constructors, the bulk adds and the converters read
  one as the dict it is in XGI, and `dual_dict` takes any mapping.
- **`add_edges_from` and `add_simplices_from` read a bunch's format as XGI does.** A second element that is not
  hashable is the edge's attributes, which may be any mapping or list of pairs that `dict.update` takes (they
  had to be a dict, and an unhashable second element was read as an id), and a str first member with no format
  raises XGI's `"Members cannot be specified as a string"`. A first item that fits no format raises
  `"Invalid ebunch format"`, where XGI fails on a variable it never set (D97).
- **`uniform_configuration_model` is XGI's algorithm.** When the degrees do not sum to a multiple of `m` it
  warns as XGI does and raises random degrees until they do, then draws `m` stubs at a time and keeps the draw as
  an edge when its nodes are distinct. It dropped the leftover stubs instead, so no warning was given and the
  degrees fell short of `k` where XGI's reach it (D30 retired). Its errors are XGI's (`m = 0` raises
  `ZeroDivisionError`, more degrees to raise than nodes XGI's `ValueError`); it leaves the caller's `k` as it was,
  where XGI raises the degrees in it, and refuses a degree that is not a non-negative integer and a negative `m`
  (D95). Seeds still give the library's own draws (D43).
- **`max_edge_order` and `is_uniform` give -1 for empty edges**, as XGI does: an empty edge's order is -1, as
  `H.edges.order` gives it. `max_edge_order` gave `None` when every edge was empty, and `is_uniform` gave `False`
  when the only size left after the singletons was 0 (REV-1 and REV-2 retired). The Rust core still gives
  `None`, which a `usize` order cannot avoid.
- **`None` is refused as an id**, as XGI refuses it: `add_node(None)`, an edge or simplex holding `None` and an
  edge id `None` raise `XGIError("None cannot be a node or edge")` (`add_simplex` XGI's `ValueError`), on every
  way of adding them and in the constructors; they added a node or an edge `None`. An edge, directed edge or
  simplex refused for one of its members or its id is not added at all and spends no id; XGI raises after
  storing part of it (D7). An unhashable member left the members before it behind as ids naming no node
  (`1 in D` was `True` after `D.add_edge(([1], [[2]]))` raised). `add_edges_from` raises XGI's
  `"Invalid ebunch format"` for an unhashable member (it raised `TypeError`), an unhashable id raises Python's
  own error for a dict key, and the duplicate-id warning of `Hypergraph.add_edges_from` prints the members as
  given (`cannot add edge [5].`; it printed `{5}`), as XGI's does.
- **`iter(D)` of a DiHypergraph raised `XGIError`**: the class had no `__iter__`, so Python read `D[0]`,
  `D[1]`, ..., the network attributes. It yields the node ids, as in XGI.
- **The connected functions on a network without nodes** answered (`is_connected` gave `False`,
  `largest_connected_component` an empty set); they raise XGI's `IndexError` and `ValueError`.
- **`reversed(view)`** raises XGI's `TypeError("... object is not reversible")`.
- **The view queries answer as XGI's do.** `duplicates()` kept the first id of each group by the order of the
  core's string keys, so of edges 10 and 9 with the same members it kept 10; it keeps the first by Python's
  `sorted`, as XGI does (9), and the first added when the ids do not compare. On a filtered view,
  `duplicates()`, `lookup()`, `maximal()` and `isolates(ignore_singletons=True)` answered for the view's ids
  only; XGI's read the whole network, and so do they now. `lookup()` of an unhashable member raises Python's own
  `TypeError`, and `neighbors()` returns a set that iterates as XGI's does, where its order changed from run to
  run. `maximal()` on a network with an empty edge answers, where XGI raises `TypeError` (D91).
- **The core's `EdgeView::duplicates` kept the first id of each group by string order** (`"10"` before
  `"9"`); it keeps the first edge added, the rule XGI's docstring states. `EdgeView::maximal` checks each edge
  against the edges holding its rarest member instead of every edge, with the same answers.
- **The core's `communities::kmeans` could stop after its first assignment**: it compared that assignment with
  an all-zero one, so when every point was nearest the first centroid it stopped before any centroid moved. It
  now compares each assignment only with the one before it.
- **Simpliciality on edges of 64 or more nodes** was wrong with no error in release builds, the Python wheel
  among them: the subsets were listed with a 64-bit mask whose shift wrapped, so an edge of 64 nodes counted as
  a simplex with nothing missing. The measures are now exact at any size.
- **`H.nodes(bunch)[n]` for a node outside `bunch`** returned its attributes. It raises `IDNotFound`, as in XGI;
  the same for edges and `DiHypergraph` views.
- **`H == H2` compared ids by their internal keys**, so networks with tuple or other non-`int`, non-`str` ids
  could compare wrong.
- **`cleanup(in_place=False)` of a frozen network** raised `PanicException`.
- **A network in a reference cycle was never freed.** Networks and their views now take part in Python's cycle
  collection, so a network that refers to itself through an attribute, a view, a stat or a node id is freed, as
  XGI's is. In 0.3.0 a node id that referred back to its network kept it alive.

Silent differences from XGI 1.1 that the signature audit found. Each gave a wrong result with no error.

- **`parse_edgelist` and `read_edgelist` give `str` node ids** without `nodetype`, as XGI does. Any entry that
  looked like an integer became an `int`.
- **`edges.neighbors(e, s=0)`** returned edges sharing no node with `e`.
- **`read_incidence_matrix`** raises `ValueError` for a cell that is not a number or a ragged row, as
  `numpy.loadtxt` does. It read such a cell as 0.
- **`Hypergraph(...)` and `DiHypergraph(...)` read every `add_edges_from` format**: `Hypergraph([([1, 2], {"c":
  1})])` raised `TypeError`.

Silent differences that the stats port and its differential test found:

- **A stat kept the ids it was made with**: a node added after `d = H.nodes.degree` was missing from `d.asdict()`.
- **`asnumpy()` was always `float64`**, NaN came back as `None` and an integral float as an `int`. Values keep
  their Python types, and `asnumpy()` is `np.array(aslist())`, as in XGI.
- **`clustering_coefficient` and `local_clustering_coefficient`** give the `int` 0 where XGI does (a network
  without edges; a node in at most one edge). They gave `0.0`.
- **`katz_centrality` of an empty network** raises XGI's `XGIError`. It returned `{}`.
- **Setting an attribute on a `DiHypergraph` edge moved the edge** to the end of `DH.edges`.
- **Removing a node kept the ids of the edges it removed** (`strong=True`, or an edge left empty with
  `remove_empty=True`), so `has_edge` stayed `True` for them.

Silent differences that the `SimplicialComplex` pass and its differential test found:

- **A subclass whose `__init__` calls `super().__init__(data, **attr)`** raised `TypeError`. `copy`, `dual`,
  `subhypergraph`, `largest_connected_hypergraph` and `convert_labels_to_integers` give the subclass, and
  pickling keeps it, as in XGI.
- **`Hypergraph(H)`, `Hypergraph(S)` and `DiHypergraph(D)`** dropped the source's network attributes. A keyword
  attribute wins over a copied one.
- **`convert_labels_to_integers(H)`** gave a plain `Hypergraph` without H's network attributes.
- **`largest_connected_component`**, in Rust and Python, broke a tie between components of the same size toward
  the last one; XGI's `max` keeps the first.
- **`add_simplices_from` added an empty simplex**, and warned for a simplex already present given with a taken
  id. XGI skips both silently.

Silent differences that the HIF and utilities pass and its differential test found:

- **An edge id equal to an integer hid the automatic id equal to it.** A `bool`, a NumPy integer or an integral
  `float` id did not advance the counter, so `H.add_edge([1], idx=np.int64(0)); H.add_edge([2])` listed one edge
  and counted two. Such an id now advances the counter as in XGI, and a numeric `str` id (`"5"`) no longer does:
  the automatic ids after any id are XGI's.
- **The edgelist readers made two nodes of one id**: with `nodetype=int`, `"1"` and `"01"` gave two nodes `1`
  (and `read_bipartite_edgelist` two edges for `"0"` and `"00"` with `edgetype=int`). They are one, as in XGI.
  `read_bipartite_edgelist` with `str` edge ids moved the counter past the numeric ones; `read_edgelist` added a
  line's nodes in file order where XGI adds them in the order of the line's set; a failed cast raised a message
  of its own.
- **A NaN id could not be found again** after it was added.
- **`double_edge_swap`** with a node outside its edge raises XGI's `IDNotFound`, and the removal warnings print
  ids as XGI does.

- **`clique_eigenvector_centrality` on a bipartite clique graph** (every edge of two nodes and no odd cycle, as
  in a tree): the power iteration swung between the eigenvectors of rho and -rho and stopped wherever `max_iter`
  left it. A Lanczos solver now returns the Perron vector, positive, on every connected network (D71 for XGI's
  own behaviour there).

Wrong samples from the random generators, found by the generators pass:

- **`chung_lu_hypergraph` drew too few incidences.** Its skip passed over the candidate it landed on, so a node
  never joined the largest edge (unless its probability was 1) nor the edge after one it joined: with every
  degree and size 5 on 20 nodes the mean degree was 3.84 for a target of 5. Each node-edge pair is now drawn with
  the model's probability (D80 for XGI, which has the same skip). With every degree 0 every node joined every
  edge; now none does (D83).
- **A probability below 2^-53 drew every candidate.** `fast_random_hypergraph`, `uniform_erdos_renyi_model`
  and `chung_lu_hypergraph` divided by `ln(1 - p)`, which is 0 there: `fast_random_hypergraph(30, [0, 1e-17])`
  gave all 4060 triangles, and `uniform_erdos_renyi_model(1500, 8, 10, p_type="degree")` did not finish. They now
  skip by `ln_1p(-p)` (D81 for XGI, which draws no edge there).
- **Candidates past 2^64 were never drawn.** The candidate count saturated at `u64::MAX`, so for more than 2^64
  candidate edges the sample covered only the first ones, and `n^m` with `multiedges=True` overflowed. Counts and
  indices are now exact in `u128`, and a count above 2^128 raises (D81).
- **`uniform_erdos_renyi_model` with an edge size of 0** panicked in debug builds (D84).
- **`density` wrapped around from 50 nodes.** `C(n, k)` was computed as two unchecked 128-bit products,
  which wrap in release builds: on 99 nodes `density(H, order=20)` was 6.3e-17 where XGI's is 4.9e-20. The
  count is now exact in `u128` and scaled past it (`utils::combinatorics`), so `density` agrees with XGI, and
  past 1.8e308 possible edges, where XGI raises `OverflowError`, it gives the rational (D85).
- **`katz_centrality` on 1024 nodes or more** used an attenuation of 0 where XGI's `1 / 2**n` is subnormal.

Silent differences that the convert pass and its differential test found:

- **A view's sets of string ids iterated in another order than XGI's.** XGI's `members` and `memberships` hand
  out a copy of the stored set, which for more than four members can iterate in another order; the library now
  copies too. `SimplicialComplex(H)` numbers faces in that order, so for a string-id edge of five or more members
  its face ids differed from XGI's.

### Rust version

- The topology crate's floor is 1.97.1, like the Bevy crate's.

## [0.3.0] - 2026-11-30

Mirrors XGI 1.1. The first version on crates.io.

The Python package and the conformance gate now mirror XGI 1.1 instead of XGI 0.10.2. Several changes
break code written against 0.2.0; they come first.

### Changed

- **The mirror's target is XGI 1.1.** XGI is pinned at exactly 1.1, the gate refuses any other version, and
  XGI 1.1's own test suite is what `mise run py:gate` replays. `compat/upstream_tests.toml` locks the tag, the
  commit and every imported file.
- **`members`, `dimembers`, `head` and `tail` default to a dict.** Called without an edge, the edge views return
  `{edge id: members}`; `dtype=list` gives the old list, and any other `dtype` raises `XGIError`
  ("Unrecognized dtype").
- **`repr` is dict-shaped**: `Hypergraph({0: {1, 2}})`, and likewise for `SimplicialComplex` and `DiHypergraph`.
- **View methods are gone from the network objects.** `H.members(...)` and `H.memberships(...)` are
  `H.edges.members(...)` and `H.nodes.memberships(...)`. The stat methods stay. The Rust API is unchanged.
- **`cleanup` removes empty edges unless `empties=True`**, in Python (`Hypergraph.cleanup`,
  `DiHypergraph.cleanup`) and in Rust. `empties` sits before `multiedges`, so a positional caller of
  `cleanup(False, False, True)` now sets `empties`. In Rust, `Hypergraph::cleanup` takes a `CleanupOptions`
  struct instead of positional flags.
- **`add_nodes_from` reads a dict as its items, and a 2-tuple as `(node, attributes)`**: `(1, None)` is node
  `1` with no attributes, `(1, {"a": 1})` sets attributes, `(1, 2)` raises `TypeError`. Use a list of ids, or
  a 3-tuple, for tuple-shaped node ids.
- **The exception types of XGI 1.x.** `DiHypergraph.add_edge` raises `TypeError` for an edge that is not a
  list or tuple; the list forms of `add_edges_from` raise `ValueError("Invalid ebunch format")`;
  `add_node_to_edge` and `remove_node_from_edge` raise `ValueError("Invalid direction!")`;
  `SimplicialComplex.add_simplex` and `add_simplices_from` raise `TypeError` or `ValueError` with XGI's texts.
  Code that caught `XGIError` there must catch the new types.
- **An explicit edge id `0` advances the counter** (XGI issue 720), in Rust and Python: after
  `add_edge(members, idx=0)` the next automatic id is `1`, not `0`.
- **`ring_lattice` takes `with_positions`** (Rust: a fifth argument; Python: a keyword). The edge list is
  public as `ring_lattice_edges`.
- **`watts_strogatz_hypergraph` gives other hypergraphs for the same seed.** It follows XGI 1.1's rewiring:
  the originating node stays, the replacement is drawn among the nodes that share no edge with it, and each
  edge keeps its id. Rust and Python users get different results from 0.3.0 on.
- **The uniform generators have XGI 1.x's names, in Rust and Python, with no alias:**
  `uniform_erdos_renyi_model` (was `uniform_erdos_renyi_hypergraph`) and `uniform_configuration_model` (was
  `uniform_hypergraph_configuration_model`).
- The divergence register (`compat/divergences.toml`) is re-measured against XGI 1.1: 37 entries. D11, D14 and
  D17 are retired, as XGI 1.1 agrees with the library there; D7, D9, D30, D34 and D36 are reworded; D40 to D43
  are new. The evidence is in `docs/superpowers/specs/evidence/2026-11-21-xgi-1-1-register-pass.md`.

### Removed

- The Python dynamics package (the Kuramoto functions), `to_hypergraph_dict` and `from_hypergraph_dict`,
  `read_json` and `write_json`, `request_json_from_url` and its cached form, as XGI 1.x removed them.
- In Rust, `readwrite::json` and the `hypergraph_dict` conversions in `convert`.
- The old generator names: `uniform_erdos_renyi_hypergraph`, `uniform_hypergraph_configuration_model`, and in
  Python `uniform_HSBM`, `uniform_HPPM` and `dcsbm_hypergraph`.
- The Kuramoto code stays in Rust behind the `dynamics` feature, as the crate's own extra. It is no longer
  checked against XGI.

### Added

- **The core crate is ready for crates.io.** It carries XGI's license (`LICENSE-XGI.md`), docs.rs
  labels each item with the feature that turns it on, and `.github/workflows/release.yml` publishes a
  version tag through crates.io trusted publishing. The CLI crate is marked `publish = false`;
  `CONTRIBUTING.md` says how a release is made.
- The growth generators of XGI 1.1: `pseudofractal_simplicial_complex`, `apollonian_complex` and
  `network_geometry_flavor` (Rust `generators::growth`, Python `generators.growth`). In Python the first two
  equal XGI's id for id; the Rust versions have XGI's counts and structure under other labels (D42).
- `simplicial_chung_lu_hypergraph` and `random_nested_hypergraph` (Rust: with `NestedEpsilon`).
- Every seeded binding takes a numpy `Generator` as well as an int or `None`; a `Generator` gives one draw and
  so advances. Seeded generators give the same result for the same seed, with the same statistical properties
  as XGI's but not its draws (D43); `tests/test_generator_statistics.py` compares them with XGI 1.1.
- `_edge_uid` on the three classes (read-only, D41), and `next_edge_id` in Rust.
- `dtype=` on the node views' `memberships` (and `dimemberships`), and the deprecated `sources` and
  `targets` on the directed edge view.
- `add_weighted_edges_from` and `add_weighted_simplices_from`.
- `duplicate_groups` on the node and edge views of `Hypergraph` and `SimplicialComplex` (not on the directed
  views: D40).
- The `pos` stat and `pos(n)` on `Hypergraph` and `DiHypergraph`.
- `SimplicialComplex.edges.filterby`, and `num_edges_order` on a complex.
- `DiHypergraph.edges.empty()`.
- The gate: XGI's tests are imported by tag (`mise run py:import-tests v1.1`) and cannot reach the real XGI;
  XGI's license travels with them in `tests/ported/LICENSE-XGI.md`; a methods audit
  (`compat/method_gaps.toml`) lists every public name XGI has on a class, view or stat that the library lacks.
- A Bevy crate, `hypergraph-rs-bevy` (not published), with `FieldPlugin`: a ground of regions
  that bends or rises and sinks in blocks, hatched outlines of hyperedges, particles, and marks
  that move along paths in beats; and the `field` example. `mise run rust:bevy` checks it.

### Rust version

- The Bevy crate's floor is 1.97.1 (Bevy 0.20.1's); the rest of the workspace keeps its own.

### Fixed

Silent differences from XGI 1.1 that the 2026-11-30 parity audit found. Each gave a wrong result with no
error. The evidence is in `docs/superpowers/specs/evidence/2026-11-30-parity-audit-fixes.md`.

- **`edges.maximal()` defaults to `strict=False`**, as XGI does, on `Hypergraph` and `SimplicialComplex`.
  It defaulted to `strict=True`, which drops duplicated maximal edges.
- **`SimplicialComplex(incoming_data=...)`** builds the complex. The parameter was named
  `incoming_simplices`, so the keyword was stored as a network attribute and the complex came out empty.
- **`add_simplices_from` and `add_weighted_simplices_from` take `max_order`.** `add_simplices_from` stored the
  keyword as an attribute on every simplex, and `add_weighted_simplices_from` raised `NotImplementedError`.
  A simplex larger than `max_order` is replaced by its faces up to `max_order`, as XGI's docstring says. XGI's
  code adds every proper face instead, so the two differ when `max_order` is below the simplex's order minus 1
  (D44).
- **`cleanup()` returns the network** on `Hypergraph` and `DiHypergraph`: the network itself in place, a copy
  with `in_place=False`. It returned `None` in place (D34, now retired).
- **`seed=None` draws a fresh seed** in every seeded Python function, so two unseeded calls differ, as in
  XGI. It meant seed 0, so unseeded ensembles were copies of one sample. The Rust crate keeps `None` as seed 0
  (D43, reworded).

### Not yet mirrored

These existed in XGI 0.10.2 and are still deferred stubs or registered gaps: the three block-model generators
under their 1.x names (`uniform_stochastic_block_model`, `uniform_planted_partition_model`,
`degree_corrected_stochastic_block_model_hypergraph`), `barycenter_spring_layout` and
`weighted_barycenter_spring_layout`, `node_swap`, the flag complexes, node removal on `SimplicialComplex`,
`cleanup` and the stat methods on `SimplicialComplex`, the `attrs` stat on the complex views, and
`utils.update_uid_counter`.

Three parts of XGI 1.1 are each a later plan of their own (`tests/EXCLUSIONS.md`): the online data loaders
(`load_ahorn_data`, `load_hypergraphx_data`, `request_from_url`), user-defined statistics (`nodestat_func` and
its siblings, `dispatch_stat`), and XGI's documentation examples run as tests. Drawing with matplotlib and
`xgi.skill` stay out of scope.

## [0.2.0] - unreleased

Mirrors XGI 0.10.2. Never published.

### Added

- A value on every membership. `Hypergraph` has `member_data`, `set_member_data`,
  `members_with_data` (in the same order as `members()`) and `add_node_to_edge_with_data`.
  `DiHypergraph` has `member_data`, `set_member_data` and `add_node_to_edge_with_data`, which
  take the role (`DiRole::Tail` or `DiRole::Head`), and `dimembers_with_data`, which returns the
  tail and the head together. A new membership carries `M::default()`;
  a member that leaves and comes back starts from it again. XGI has no value on a membership,
  so the XGI-compatible formats, the Python package and the WASM bindings do not carry it.
- Runnable examples: `quickstart` and `membership_data`.
- A `geometry` feature, on by default, with the module `geometry`, whose shared aliases are `Point`,
  `Rect` and `ClosedPath`: the outline of a weighted set of points or of a hyperedge
  (`weighted_outline`, `edge_outline`, with `OutlineParams`, `WeightedOutline`, `EdgeOutline`, and
  the constants `DEFAULT_LEVEL_FRACTION` and `DEFAULT_MAX_GRID_NODES`; shaped as `Outline::Ring`,
  `Outline::Capsule` or `Outline::Membrane`), iso-lines of a scalar grid (`ScalarGrid`, `iso_lines`,
  `signed_area`, `contains`), placement at a weighted mix of fixed points (`barycentre`,
  `corner_mix`, `anchored_placement`, with `Positions` and `Placement`), and spreading of
  overlapping points in fixed steps (`spread`, `SpreadParams`, `SpreadReport`, and the constant
  `DEFAULT_MAX_NEIGHBOURS`). Errors are `GeometryError`. Every result is the same bits on every
  machine.
- A crate-level guide in the API docs, a README, a contributing guide, and this changelog.
- Package metadata (keywords, categories, readme, documentation) and the license text in the
  packed crate, so the crate can be packed with `cargo package`.
- cargo-deny, CodeQL, Dependabot and a security policy (`SECURITY.md`).
- Checks: `mise run rust:check` now also lints, tests and documents the core crate with every
  feature on, and runs `mise run rust:features`, which builds every feature alone without the
  defaults. `mise run rust:msrv` builds the workspace, and the core crate with every feature
  on, at the minimum Rust version.

### Changed

- `members()` and `memberships()` take constant time for each neighbour. They found each id by
  scanning every id, so an edge of 100,000 members took billions of comparisons to read. A
  reverse map, kept in step with the forward one, replaces the scan. The order of the ids is
  the same as before.
- Everything is raised to its newest version: every crate (among them PyO3 and rust-numpy
  0.30, h3o 0.11 and sprs 0.11.6), the pinned toolchain (Rust 1.100.0), and the Python that
  the conformance gate runs on in CI (3.14). The code is changed where the newer lints asked.
- The stub CLI and WASM crates no longer declare dependencies they do not use.
- The yanked `chacha20` is replaced.
- The package address is now https://github.com/percy-raskova/hypergraph-rs, and the
  `homepage` entry is gone.
- The Python and WASM binding crates are marked `publish = false`. Nothing is published.

### Fixed

- The documentation of `EdgeError::EmptyMembers` no longer claims the opposite of what the
  code does.
- The conformance jobs in CI work, and every action is pinned to a full commit.

### Rust version

- The minimum Rust version is now 1.90, up from 1.85. It is the lowest version the newest
  dependencies allow, and it holds for the workspace and for every feature.
- In 0.1.0 the floor of 1.85 did not hold for `cells3d` and `raster-png`: `h3o` 0.10 needed
  Rust 1.87, and nothing checked it. `mise run rust:msrv` now builds every feature at the
  floor.

## [0.1.0]

Mirrors XGI 0.10.2. Never published.

The port of XGI to Rust, on top of rustworkx-core.

- `Hypergraph`, `DiHypergraph` and `SimplicialComplex`, with insertion-ordered listings.
- Algorithms, statistics, generators, readers and writers, layouts, a scene graph with SVG
  output, conversions, Kuramoto dynamics and spectral clustering, each behind a feature flag.
- A terminal-text rasterizer, with hexagonal-cell instruments and PNG output behind the
  `cells3d` and `raster-png` features.
- A Python package built with maturin, and the XGI conformance gate that replays XGI's test
  suite against it.
- Stub crates for a command line tool and WASM bindings.
