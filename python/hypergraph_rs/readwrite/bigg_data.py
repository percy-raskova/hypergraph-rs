"""Load a metabolic network from the BiGG models database.

XGI parity: ``xgi/readwrite/bigg_data.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import load_bigg_data

__all__ = [
    "load_bigg_data",
]
