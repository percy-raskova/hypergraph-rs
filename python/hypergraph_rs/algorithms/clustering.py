"""Algorithms for computing nodal clustering coefficients.

XGI parity: ``xgi/algorithms/clustering.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    clustering_coefficient,
    local_clustering_coefficient,
    two_node_clustering_coefficient,
)

__all__ = [
    "clustering_coefficient",
    "local_clustering_coefficient",
    "two_node_clustering_coefficient",
]
