"""Methods for converting to and from bipartite graphs.

XGI parity: ``xgi/convert/bipartite_graph.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    from_bipartite_graph,
    to_bipartite_graph,
)

__all__ = [
    "from_bipartite_graph",
    "to_bipartite_graph",
]
