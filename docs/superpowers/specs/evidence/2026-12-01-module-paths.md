# XGI's module paths (2026-12-01)

A pass that followed the exact-simpliciality pass. It changes no register entry.

Code written for XGI imports from its submodules as well as from the package: `from xgi.algorithms.connected
import is_connected`, `xgi.core.hypergraph.Hypergraph`, `mock.patch("xgi.readwrite.xgi_data.request_from_url")`.
The audit of 2026-11-30 found 24 of XGI 1.1's 65 modules missing under `hypergraph_rs`, and seven more that held
only part of XGI's names. Every name XGI's `__all__` lists was already exported by the matching package, so the
gap was the paths, not the functions.

## What changed

- 23 modules added, one for each missing XGI module but `xgi.skill`. Each re-exports, from its package, the
  names of XGI's `__all__`, in XGI's order. The package binds the names before it imports the module, so a name
  is one object at every path, as in XGI. `drawing.draw_utils` holds only private helpers in XGI and has no
  `__all__`; the module here is empty and has none either.
- Each package imports its new modules last, so `hypergraph_rs.convert.graph` is an attribute after `import
  hypergraph_rs` alone, as `xgi.convert.graph` is. `algorithms.assortativity` was importable only by path; it
  is now an attribute too.
- `xgi.drawing.draw` is the drawing function, not the module: XGI's package star-imports the module over its own
  name. The package here does the same, so `hypergraph_rs.drawing.draw` and `import hypergraph_rs.drawing.draw
  as m` give the function. (`from . import draw` would find the function and load nothing, so the module is
  loaded with `importlib.import_module`.)
- `algorithms.assortativity`, `algorithms.properties`, `generators.classic`, `generators.random`,
  `generators.simplicial_complexes`, `generators.uniform` and `utils.utilities` now carry XGI's full `__all__`.
- Public names XGI defines outside `__all__`, now ported: `core.views.IDView`, `algorithms.centrality.apply`,
  `readwrite.edgelist.generate_edgelist`, `readwrite.bipartite.generate_bipartite_edgelist`. `utils.crest_r`,
  which was a deferred stub, is XGI's code. The views are Rust classes and cannot inherit from a Python class,
  so `IDView` is an abstract `Mapping` and `Set` that the four view classes are registered with; XGI's `IDView`
  is never used on its own either (its methods read state only its subclasses set).

`xgi.skill` (XGI's agent skill, new in 1.1) is left for later: it documents `barycenter_spring_layout`,
`load_xgi_data` and XGI's drawing, which are still deferred here, and its snippets should run.

## Measured

In the repository's `.venv` (Python 3.14.6, `xgi==1.1`), against the library built with `maturin develop
--release`. `tests/ported/test_module_paths_differential.py` (209 cases) walks XGI's package tree and checks,
for each module: that it exists here (and that the only one missing is `xgi.skill`); that `__all__` is XGI's
list; that every public name XGI's module defines exists; and that where XGI exports one object at several
paths, the port does too. Attribute access to the submodules after importing the package alone is compared in
fresh interpreters. `apply`, the two edgelist generators and `crest_r` are compared with XGI's on the same
inputs.
