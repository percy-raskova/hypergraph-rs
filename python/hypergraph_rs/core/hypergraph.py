"""Base class for undirected hypergraphs.

XGI parity: ``xgi/core/hypergraph.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import Hypergraph

__all__ = [
    "Hypergraph",
]
