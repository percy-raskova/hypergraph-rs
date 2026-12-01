"""Community detection via clustering of Laplacian eigenvectors.

XGI parity: ``xgi/communities/spectral.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import spectral_clustering

__all__ = [
    "spectral_clustering",
]
