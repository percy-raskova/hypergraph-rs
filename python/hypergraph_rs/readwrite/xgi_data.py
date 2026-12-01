"""Load a data set from the xgi-data repository or a local file.

XGI parity: ``xgi/readwrite/xgi_data.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    load_xgi_data,
    download_xgi_data,
)

__all__ = [
    "load_xgi_data",
    "download_xgi_data",
]
