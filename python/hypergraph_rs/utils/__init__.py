"""Utils (mirrors xgi/utils/__init__.py)."""
from copy import deepcopy
from itertools import chain, combinations
from math import ceil, log1p, log

import numpy as np

from .._deferred import make_deferred
from ..exception import IDNotFound, XGIError

_BOUND = ['dual_dict', 'get_network_type', 'subfaces', 'update_uid_counter']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 12 binds it



# XGI's code (``xgi/utils/utilities.py``): a lazy ``itertools.chain`` of tuples, single use, as in XGI.
def powerset(
    iterable,
    include_empty=False,
    include_full=False,
    include_singletons=True,
    max_size=None,
):
    """Returns all possible subsets of the elements in iterable, with options
    to include the empty set and the set containing all elements, and to set
    the maximum subset size.

    Parameters
    ----------
    iterable : list-like
        List of elements
    include_empty: bool, default: False
        Whether to include the empty set
    include_singletons: bool, default: True
        Whether to include singletons
    include_full: bool, default: False
        Whether to include the set containing all elements of iterable
    max_size: int, default: None
        Maximum size of the returned subsets.

    Returns
    -------
    itertools.chain

    Notes
    -----
    include_empty overrides include_singletons if True: singletons will always
    be included if the empty set is.
    Likewise, max_size will override other arguments: if set to -1, no subset
    will be returned.

    Examples
    --------
    >>> import xgi
    >>> list(xgi.powerset([1,2,3,4])) # doctest: +NORMALIZE_WHITESPACE
    [(1,), (2,), (3,), (4,), (1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4),
     (1, 2, 3), (1, 2, 4), (1, 3, 4), (2, 3, 4)]

    """

    start = 1 if include_singletons else 2
    start = 0 if include_empty else start  # overrides include_singletons if True

    s = list(iterable)

    if max_size is None:
        max_size = len(s) if include_full else len(s) - 1
    else:
        max_size = min(max_size, len(s))

    return chain.from_iterable(combinations(s, r) for r in range(start, max_size + 1))


def convert_labels_to_integers(net, label_attribute="label", in_place=False):
    """Relabel node and edge IDs to be sequential integers.

    XGI parity: ``xgi/utils/utilities.py``, ported as is. The new ids follow the
    network's node and edge order, each node and edge keeps a deep copy of its
    attributes, and its old id is stored under ``label_attribute``.

    Parameters
    ----------
    net : Hypergraph, DiHypergraph, or SimplicialComplex
        The higher-order network of interest

    label_attribute : string, default: "label"
        The attribute name that stores the old node and edge labels

    in_place : bool, optional
        Whether the relabeling should modify the network in-place or return a new
        network.

    Returns
    -------
    Hypergraph, DiHypergraph, or SimplicialComplex
        A new higher-order network with nodes and edges with sequential IDs starting at 0.
        The old IDs are stored in the "label" attribute for both nodes and edges.

    Notes
    -----
    The "relabeling" will occur even if the node/edge IDs are sequential.
    Because the old IDs are stored in the "label" attribute for both nodes and edges,
    the old "label" values (if they exist) will be overwritten.
    """
    from ..core import DiHypergraph, Hypergraph, SimplicialComplex

    node_dict = dict(zip(net.nodes, range(net.num_nodes)))
    edge_dict = dict(zip(net.edges, range(net.num_edges)))

    if not in_place:
        net = net.copy()

    node_attrs = net._node_attr.copy()
    edge_attrs = net._edge_attr.copy()
    edges = net._edge.copy()
    net.clear(remove_net_attr=False)
    net.add_nodes_from((idx, deepcopy(node_attrs[n])) for n, idx in node_dict.items())
    net.set_node_attributes({idx: {label_attribute: n} for n, idx in node_dict.items()})
    if isinstance(net, SimplicialComplex):
        net.add_simplices_from(
            (
                {node_dict[n] for n in edge},
                edge_dict[e],
                deepcopy(edge_attrs[e]),
            )
            for e, edge in edges.items()
        )
    elif isinstance(net, Hypergraph):
        net.add_edges_from(
            (
                {node_dict[n] for n in edge},
                edge_dict[e],
                deepcopy(edge_attrs[e]),
            )
            for e, edge in edges.items()
        )
    elif isinstance(net, DiHypergraph):
        net.add_edges_from(
            (
                [
                    {node_dict[n] for n in edge["in"]},
                    {node_dict[n] for n in edge["out"]},
                ],
                edge_dict[e],
                deepcopy(edge_attrs[e]),
            )
            for e, edge in edges.items()
        )

    net.set_edge_attributes({idx: {label_attribute: e} for e, idx in edge_dict.items()})

    if not in_place:
        return net


def find_triangles(G):
    """Returns list of 3-node cliques present in a graph

    XGI parity: ``xgi/utils/utilities.py``, ported as is.

    Parameters
    ----------
    G : networkx Graph
        Graph to consider

    Returns
    -------
    list of 3-node cliques (triangles)
    """

    triangles = set(
        frozenset((n, nbr, nbr2))
        for n in G
        for nbr, nbr2 in combinations(G[n], 2)
        if nbr in G[nbr2]
    )
    return [set(tri) for tri in triangles]


def binomial_sequence(k, N):
    """Returns the set of all the distinct strings (order counts) with k ones
    and N-k zeros. binomial_sequence(2, 4) will output '1010', '1100', '0011', '0110',
    '0101' and '1001'.

    XGI parity: ``xgi/utils/utilities.py``, ported as is.

    Parameters
    ----------
    k : int
        Number of ones in the strings. Must be greater or equal to zero.
    N : int
        Length of the strings. Must be positive as well.

    Returns
    -------
    res : set
        Set containing all the strings (they are distinct). The empty set is
        returned if N = 0 or if k > N.
    """

    if k < 0 or N < 0:
        raise ValueError("binomial_sequence must be given positive integers.")

    res = set()

    if k == 0:
        res = {"0" * N}
    elif N == 0:
        pass
    else:  # k and N are greater than zero
        for seq in binomial_sequence(k, N - 1):
            res.add(seq + "0")
        for seq in binomial_sequence(k - 1, N - 1):
            res.add(seq + "1")
    return res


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
request_from_url = make_deferred("request_from_url")
request_from_url_cached = make_deferred("request_from_url_cached")
from .tensor import pairwise_incidence, ttsv1, ttsv2  # noqa: E402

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
# `xgi.utils.utilities.min_where`. Imported LAST: `utilities.py` imports this package's names, so
# they must all be bound first.
from . import utilities  # noqa: E402,F401
from .utilities import crest_r  # noqa: E402,F401  (an attribute of xgi.utils, not in its __all__)

# `xgi.utils.Trie` (from `from .trie import *`; not in `xgi.utils.__all__`, so not in ours).
from . import trie  # noqa: E402,F401
from .trie import Trie  # noqa: E402,F401
