"""Methods for converting to and from bipartite edgelists.

XGI parity: ``xgi/convert/bipartite_edges.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    from_bipartite_edgelist,
    to_bipartite_edgelist,
)

__all__ = [
    "from_bipartite_edgelist",
    "to_bipartite_edgelist",
]
