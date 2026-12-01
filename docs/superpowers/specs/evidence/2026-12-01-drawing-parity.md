# Register changes from the 2026-12-01 drawing pass

A pass that followed the return-types pass. It makes the ten matplotlib drawing functions XGI's code and
retires D39. No entry is added or reworded.

## What was wrong

`draw` rendered the library's own scene graph (`H.render("hyperedge_aware")`) with matplotlib and returned a
bare `Axes`; `draw_nodes` and `draw_hyperedges` were aliases of it with the signature `(*args, **kwargs)` (D39,
and three signature gaps); and `draw_simplices`, `draw_node_labels`, `draw_hyperedge_labels`,
`draw_multilayer`, `draw_bipartite`, `draw_undirected_dyads` and `draw_directed_dyads` were deferred stubs that
raised `NotImplementedError`. XGI's own `drawing/test_draw.py` and `test_draw_utils.py` were excluded whole.

## What changed

`hypergraph_rs/drawing/draw.py` and `draw_utils.py` are XGI's files over the library's networks, layouts and
stats. matplotlib stays optional: the package imports the two modules only when matplotlib is installed, and
otherwise binds each drawing function to a stub that raises `ImportError` naming the `mpl` extra, as `draw` did.
The `mpl` extra now brings networkx too, which the default layouts of `draw` (`barycenter_spring_layout`) and
`draw_bipartite` (`bipartite_spring_layout`) need, as in XGI. `H.render()`, the library's matplotlib-free scene
graph, is unchanged. `compat/partial_symbols.toml` records all ten functions as needing matplotlib (it recorded
three).

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`, matplotlib 3.11.2, networkx 3.7), against the library
built with `maturin develop --release`. `tests/ported/test_draw_differential.py` (36 cases) draws with every
function on both libraries, with the same positions (from the layouts, which are XGI's for a seed), over a
hypergraph with a singleton edge and an isolated node, a simplicial complex and a directed hypergraph, with
default, constant, per-element and stat-valued styling (`node_fc`, `edge_fc`, `node_size`, `node_lw`,
`dyad_color`, `dyad_lw`, colormaps, `hull`, `max_order`, `rescale_sizes`, labels, arrows). The returned
structure, the axis limits, and every artist (kind, z-order, offsets, paths, face and edge colors, widths,
sizes, styles, texts) agree exactly, and so do the errors for a bad color, an unknown keyword, a network of the
wrong kind and a wrong number of colors. `draw_multilayer`'s 3D collections are compared by their 3D faces,
segments and colors, since their projected paths follow the view. matplotlib pads polygons of different lengths
into one array made with `np.empty` and marks the padding invalid, so only the real vertices are compared: the
padding is uninitialized memory, and the automatic z limits matplotlib computes from it differ from call to call
(one of XGI's calls gave limits near 1e252), so they are not compared either. Run with memory filled with junk
before each call, the raw padded faces took 6 different values in 40 calls and the compared records none. XGI's own `drawing/test_draw.py` (18 tests) and `test_draw_utils.py`
(3 tests) now run; their 2 file exclusions are removed.

### Ready-to-paste TOML

```toml
```

## Verdicts

62 entries ship: D39 retired.
