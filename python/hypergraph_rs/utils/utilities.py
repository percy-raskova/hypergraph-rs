"""General utilities (mirrors xgi/utils/utilities.py).

The package binds or defines these names before it imports this module, and the module gives them
XGI's import path. ``min_where`` and ``crest_r`` are XGI's own code, which XGI defines here too.
"""

import numpy as np

from . import (  # noqa: F401
    IDDict,
    binomial_sequence,
    convert_labels_to_integers,
    dual_dict,
    find_triangles,
    geometric,
    get_network_type,
    hist,
    powerset,
    request_from_url,
    request_from_url_cached,
    subfaces,
    update_uid_counter,
)
from ._http import (  # noqa: F401 - XGI's private HTTP helpers, at XGI's import path
    _HTTP_RETRY_ATTEMPTS,
    _HTTP_RETRY_BACKOFF_SECONDS,
    _backoff_for_attempt,
    _get_with_retry,
    _parse_response,
)

__all__ = [
    "IDDict",
    "dual_dict",
    "powerset",
    "update_uid_counter",
    "find_triangles",
    "request_from_url",
    "request_from_url_cached",
    "subfaces",
    "convert_labels_to_integers",
    "hist",
    "binomial_sequence",
    "get_network_type",
    "geometric",
    "crest_r",
]


def crest_r():
    """The reversed ``crest`` colormap of seaborn, as three anchor colours (XGI's default colormap
    for edges). matplotlib is imported when the colormap is built, as in XGI."""
    palette = [
        (0.17363177, 0.19076859, 0.44549087),
        (0.20350004, 0.5231837, 0.55370601),
        (0.6468274, 0.80289262, 0.56592265),
    ]
    from matplotlib.colors import LinearSegmentedColormap

    return LinearSegmentedColormap.from_list("crest_r", palette)


def min_where(dicty, where):
    """Minimum of `dicty`'s values among keys where `where[key]` is truthy — XGI parity:
    `xgi/utils/utilities.py::min_where`. Pure Python; no core dependency."""
    min_val = np.inf
    for key in dicty.keys():
        if where[key] and dicty[key] < min_val:
            min_val = dicty[key]
    return min_val
