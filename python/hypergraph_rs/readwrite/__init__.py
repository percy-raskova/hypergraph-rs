"""Readwrite (mirrors xgi/readwrite/__init__.py)."""
from .._deferred import make_deferred

_BOUND = ['read_bipartite_edgelist', 'write_bipartite_edgelist', 'parse_bipartite_edgelist', 'read_edgelist', 'write_edgelist', 'parse_edgelist', 'read_incidence_matrix', 'write_incidence_matrix']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 12 binds it

# HIF, in Python over convert.to_hif_dict / from_hif_dict (all three network classes)
from .hif import read_hif, read_hif_collection, write_hif, write_hif_collection  # noqa: E402

# The online data loaders: XGI's code, requesting with requests (the `online` extra) when called.
from .ahorn_data import load_ahorn_data  # noqa: E402
from .bigg_data import load_bigg_data  # noqa: E402
from .hypergraphx_data import load_hypergraphx_data  # noqa: E402
from .xgi_data import download_xgi_data, load_xgi_data  # noqa: E402

__all__ = ['load_bigg_data', 'read_bipartite_edgelist', 'write_bipartite_edgelist', 'parse_bipartite_edgelist', 'read_edgelist', 'write_edgelist', 'parse_edgelist', 'read_hif', 'write_hif', 'read_hif_collection', 'write_hif_collection', 'read_incidence_matrix', 'write_incidence_matrix', 'load_xgi_data', 'download_xgi_data', 'load_ahorn_data', 'load_hypergraphx_data']

# XGI's submodules, at XGI's import paths (``xgi.readwrite.<module>``). The loaders' modules are
# imported above; the others re-export the names bound above, so they are imported last.
from . import ahorn_data, bigg_data, bipartite, edgelist, hypergraphx_data, incidence, xgi_data  # noqa: E402,F401
