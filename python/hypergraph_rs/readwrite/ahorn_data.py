"""Load data sets from the AHORN dataset repository.

XGI parity: ``xgi/readwrite/ahorn_data.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import load_ahorn_data

__all__ = [
    "load_ahorn_data",
]
