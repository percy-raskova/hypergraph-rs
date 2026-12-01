"""Linalg (mirrors xgi/linalg/__init__.py).

The matrices are XGI's code (``hypergraph_matrix``, ``laplacian_matrix``, ``hodge_matrix``) over the
library's networks, with the incidence structure, the boundary matrices and the tensor entries from the Rust
core.
"""

from .hodge_matrix import boundary_matrix, hodge_laplacian
from .hypergraph_matrix import (
    adjacency_matrix,
    adjacency_tensor,
    clique_motif_matrix,
    degree_matrix,
    incidence_matrix,
    intersection_profile,
)
from .laplacian_matrix import laplacian, multiorder_laplacian, normalized_hypergraph_laplacian

__all__ = ['boundary_matrix', 'hodge_laplacian', 'adjacency_matrix', 'incidence_matrix', 'intersection_profile', 'clique_motif_matrix', 'degree_matrix', 'adjacency_tensor', 'laplacian', 'multiorder_laplacian', 'normalized_hypergraph_laplacian']
