"""Generators for some simple hypergraphs.

XGI parity: ``xgi/generators/simple.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    star_clique,
    sunflower,
)

__all__ = [
    "star_clique",
    "sunflower",
]
