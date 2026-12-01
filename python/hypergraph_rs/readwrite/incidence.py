"""Read from and write to incidence matrices.

XGI parity: ``xgi/readwrite/incidence.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    read_incidence_matrix,
    write_incidence_matrix,
)

__all__ = [
    "read_incidence_matrix",
    "write_incidence_matrix",
]
