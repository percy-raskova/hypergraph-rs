"""Base class for directed hypergraphs.

XGI parity: ``xgi/core/dihypergraph.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import DiHypergraph

__all__ = [
    "DiHypergraph",
]
