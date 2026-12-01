"""Load data sets from the hypergraphx-data repository.

XGI parity: ``xgi/readwrite/hypergraphx_data.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import load_hypergraphx_data

__all__ = [
    "load_hypergraphx_data",
]
