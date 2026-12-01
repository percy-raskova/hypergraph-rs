"""Algorithms for computing shortest paths in a hypergraph.

XGI parity: ``xgi/algorithms/shortest_path.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    single_source_shortest_path_length,
    shortest_path_length,
)

__all__ = [
    "single_source_shortest_path_length",
    "shortest_path_length",
]
