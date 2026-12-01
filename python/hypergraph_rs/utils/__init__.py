"""Utils (mirrors xgi/utils/__init__.py)."""
from math import ceil, log1p, log

import numpy as np

from .._deferred import make_deferred
from ..exception import IDNotFound, XGIError

_BOUND = ['convert_labels_to_integers', 'dual_dict', 'get_network_type', 'powerset', 'subfaces', 'update_uid_counter']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 12 binds it

# Phase 6 built only dual_dict/powerset/subfaces/get_network_type/convert_labels_to_integers
binomial_sequence = make_deferred("binomial_sequence")
find_triangles = make_deferred("find_triangles")


def geometric(p, rng=None):
    """Generate a sample from the geometric1 distribution.

    Parameters
    ----------
    p : float in [0, 1]
        the probability
    rng : numpy.random.Generator or None, optional
        A random number generator instance. If None, a new unseeded
        instance is used. By default, None.

    Returns
    -------
    int
        the number of trials for the first success (``numpy.inf`` when p is 0)

    Raises
    ------
    ValueError
        If p is not in [0, 1].

    References
    ----------
    https://en.wikipedia.org/wiki/Geometric_distribution

    Notes
    -----
    XGI's sampler, ``ceil(log(r) / log(1 - p))`` for ``r = rng.random()``, with three
    corrections: a p outside [0, 1] (or NaN) raises instead of giving 1 or a count below 1;
    ``log1p(-p)`` keeps the denominator exact for small p, where ``log(1 - p)`` rounds to 0 below
    p = 1.1e-16 and gives infinity; and an r of exactly 0, which has no logarithm, is drawn again
    instead of giving 1 (D62).
    """
    if not 0 <= p <= 1:
        raise ValueError(f"p must be in [0, 1], got {p}.")
    if rng is None:
        rng = np.random.default_rng()
    r = rng.random()
    while r == 0.0:
        r = rng.random()
    try:
        return ceil(log(r) / log1p(-p))
    except ValueError:
        # when p = 1
        return 1
    except ZeroDivisionError:
        # when p = 0
        return np.inf
from ._hist import hist  # noqa: E402
pairwise_incidence = make_deferred("pairwise_incidence")
request_from_url = make_deferred("request_from_url")
request_from_url_cached = make_deferred("request_from_url_cached")
ttsv1 = make_deferred("ttsv1")
ttsv2 = make_deferred("ttsv2")

class IDDict(dict):
    """A dict that holds (node or edge) IDs.

    For internal use only. Adds input validation functionality to the internal dicts that hold
    nodes and edges in a network. XGI parity: ``xgi.utils.IDDict`` (a deep-import target, not in
    ``xgi.utils.__all__``, so not in ``__all__`` below).
    """

    def __getitem__(self, item):
        try:
            return dict.__getitem__(self, item)
        except KeyError as e:
            raise IDNotFound(f"ID {item} not found") from e

    def __setitem__(self, item, value):
        if item is None:
            raise XGIError("None cannot be a node or edge")
        try:
            return dict.__setitem__(self, item, value)
        except TypeError as e:
            raise TypeError(f"ID {item} not a valid type") from e

    def __delitem__(self, item):
        try:
            return dict.__delitem__(self, item)
        except KeyError as e:
            raise IDNotFound(f"ID {item} not found") from e

    def __add__(self, dict):
        d = dict.copy()
        d.update(self)
        return d


__all__ = ['binomial_sequence', 'convert_labels_to_integers', 'dual_dict', 'find_triangles', 'geometric', 'get_network_type', 'hist', 'pairwise_incidence', 'powerset', 'request_from_url', 'request_from_url_cached', 'subfaces', 'ttsv1', 'ttsv2', 'update_uid_counter']

# Deep-import target `hypergraph_rs.utils.utilities` (mirrors `xgi.utils.utilities`), e.g.
# `xgi.utils.utilities.min_where`. Imported LAST — `utilities.py` does `from . import *`,
# so this module's own globals (above) must already be fully populated first.
from . import utilities  # noqa: E402,F401
