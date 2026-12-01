"""Methods for converting to and from hyperedge lists.

XGI parity: ``xgi/convert/hyperedges.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    from_hyperedge_dict,
    to_hyperedge_dict,
    from_hyperedge_list,
    to_hyperedge_list,
)

__all__ = [
    "from_hyperedge_dict",
    "to_hyperedge_dict",
    "from_hyperedge_list",
    "to_hyperedge_list",
]
