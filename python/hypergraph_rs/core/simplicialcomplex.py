"""Base class for undirected simplicial complexes.

XGI parity: ``xgi/core/simplicialcomplex.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import SimplicialComplex

__all__ = [
    "SimplicialComplex",
]
