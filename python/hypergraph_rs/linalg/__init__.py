"""Linalg (mirrors xgi/linalg/__init__.py)."""
from .._deferred import make_deferred

_BOUND = ['adjacency_matrix', 'incidence_matrix', 'intersection_profile', 'clique_motif_matrix', 'degree_matrix', 'laplacian', 'multiorder_laplacian', 'normalized_hypergraph_laplacian']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 8 binds it

from .hodge_matrix import boundary_matrix, hodge_laplacian  # noqa: E402
from .hypergraph_matrix import adjacency_tensor  # noqa: E402

__all__ = ['boundary_matrix', 'hodge_laplacian', 'adjacency_matrix', 'incidence_matrix', 'intersection_profile', 'clique_motif_matrix', 'degree_matrix', 'adjacency_tensor', 'laplacian', 'multiorder_laplacian', 'normalized_hypergraph_laplacian']

# XGI's submodules, at XGI's import paths (``xgi.linalg.<module>``). Each re-exports the
# names above, so it is imported last.
from . import laplacian_matrix  # noqa: E402,F401
