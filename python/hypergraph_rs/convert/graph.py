"""Method for projecting a hypergraph to a graph.

XGI parity: ``xgi/convert/graph.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import to_graph

__all__ = [
    "to_graph",
]
