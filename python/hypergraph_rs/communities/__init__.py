"""Communities (mirrors xgi/communities/__init__.py).

XGI's code (``communities/spectral.py``) over the library's networks.
"""

from . import spectral
from .spectral import spectral_clustering

__all__ = ['spectral_clustering']
