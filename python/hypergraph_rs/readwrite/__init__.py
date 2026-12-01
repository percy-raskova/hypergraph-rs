"""Readwrite (mirrors xgi/readwrite/__init__.py)."""
from .._deferred import make_deferred

_BOUND = ['load_bigg_data', 'read_bipartite_edgelist', 'write_bipartite_edgelist', 'parse_bipartite_edgelist', 'read_edgelist', 'write_edgelist', 'parse_edgelist', 'read_incidence_matrix', 'write_incidence_matrix']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 12 binds it

# HIF, in Python over convert.to_hif_dict / from_hif_dict (all three network classes)
from .hif import read_hif, read_hif_collection, write_hif, write_hif_collection  # noqa: E402

# network (gated off)
load_xgi_data = make_deferred("load_xgi_data")
download_xgi_data = make_deferred("download_xgi_data")
# the online loaders are a plan of their own (owner ruling 2026-11-21: certificates checked by default)
load_ahorn_data = make_deferred("load_ahorn_data")
load_hypergraphx_data = make_deferred("load_hypergraphx_data")

__all__ = ['load_bigg_data', 'read_bipartite_edgelist', 'write_bipartite_edgelist', 'parse_bipartite_edgelist', 'read_edgelist', 'write_edgelist', 'parse_edgelist', 'read_hif', 'write_hif', 'read_hif_collection', 'write_hif_collection', 'read_incidence_matrix', 'write_incidence_matrix', 'load_xgi_data', 'download_xgi_data', 'load_ahorn_data', 'load_hypergraphx_data']

# XGI's submodules, at XGI's import paths (``xgi.readwrite.<module>``). Each re-exports the
# names above, so it is imported last.
from . import ahorn_data, bigg_data, bipartite, edgelist, hypergraphx_data, incidence, xgi_data  # noqa: E402,F401
