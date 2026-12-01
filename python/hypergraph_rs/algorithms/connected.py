"""Algorithms related to connected components of a hypergraph.

XGI parity: ``xgi/algorithms/connected.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    is_connected,
    connected_components,
    largest_connected_component,
    number_connected_components,
    node_connected_component,
    largest_connected_hypergraph,
)

__all__ = [
    "is_connected",
    "connected_components",
    "largest_connected_component",
    "number_connected_components",
    "node_connected_component",
    "largest_connected_hypergraph",
]
