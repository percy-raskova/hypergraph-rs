"""Tensor times same vector in all but one (TTSV1) and all but two (TTSV2).

XGI parity: ``xgi/utils/tensor.py``, which carries the Battelle Memorial Institute license
reproduced in ``LICENSE-XGI.md``. The products are computed by the Rust core
(``hypergraph_rs::utils::tensor``) with XGI's choice of method per edge. Two registered
differences: on the diagonal of ``ttsv2`` XGI's convolution branch builds each other node's
series from the wrong entry of ``a`` (D70), and ``banerjee_coeff`` is computed without the
cancellation that makes XGI's lose accuracy from edges of about 20 nodes (D72).

Node keys index ``a`` as numpy indexes it: an integer in ``range(-len(a), len(a))``.
"""

from collections import defaultdict
from itertools import combinations
from operator import index as _as_index

import numpy as np

from .._hypergraph_rs_core import _banerjee_coeff, _ttsv1, _ttsv2

__all__ = [
    "pairwise_incidence",
    "ttsv1",
    "ttsv2",
]


def pairwise_incidence(edge_dict, max_size):
    """Create pairwise incidence dictionary from hyperedge list dictionary

    Parameters
    ----------
    edge_dict : dict
        edge IDs are keys, edges are values
    max_size : int
        the size of the largest edge in the hypergraph

    Returns
    -------
    pairs : dict
        a dictionary with node pairs as keys and the hyperedges they appear in as values
    """
    # XGI adds the (n, n) pairs a second time when len(edge) < max_size; they are a set's
    # members already, so the second pass changes nothing and is left out.
    pairs = defaultdict(set)
    for e, edge in edge_dict.items():
        for i, j in combinations(sorted(edge), 2):
            pairs[(i, j)].add(e)
        for n in edge:
            pairs[(n, n)].add(e)
    return pairs


def banerjee_coeff(size, max_size):
    r"""Return the Banerjee alpha coefficient

    This coefficient measures the size of the set of edge blowups
    defined in the corresponding references below. For example,
    for the edge :math:`e=\{1, 3\}` in a rank 3 hypergraph, we have
    the following blowup.

    .. math::
        \beta(e) = \{1, 1, 3\}, \{1, 3, 1\}, \{1, 3, 3\}, \{3, 1, 1\}, \{3, 1, 3\}, \{3, 3, 1\}

    Parameters
    ----------
    size : int
        size of given hyperedge
    max_size : int
        maximum hyperedge size

    Returns
    -------
    float
        the Banerjee coefficient

    References
    ----------
    Anirban Banerjee, Arnab Char, and Bibhash Mondal,
    "Spectra of general hypergraphs"
    Linear Algebra and its Applications, **518**, 14-30 (2017),
    https://doi.org/10.1016/j.laa.2016.12.022

    Scalable Tensor Methods for Nonuniform Hypergraphs,
    Sinan Aksoy, Ilya Amburg, Stephen Young,
    https://doi.org/10.1137/23M1584472
    """
    return _banerjee_coeff(size, max_size)


def _positions(a, keys):
    """The positions of ``a`` that integer ``keys`` index, as numpy indexes them."""
    n = len(a)
    out = []
    for k in keys:
        i = _as_index(k)
        if not -n <= i < n:
            raise IndexError(f"index {i} is out of bounds for axis 0 with size {n}")
        out.append(i % n if n else i)
    return out


def ttsv1(node_dict, edge_dict, r, a):
    """Computes the tensor times same vector in all modes but 1.

    This method uses generating functions as described in the corresponding reference.

    Parameters
    ----------
    node_dict : dict
        A dictionary with nodes as keys and hyperedges they appear in
        as values.
    edge_dict : dict
        A dictionary with edges as keys and nodes which are members as
        values.
    r : int
        maximum hyperedge size
    a : NumPy array
        the vector to multiply the tensor by.

    Returns
    -------
    NumPy array
        The tensor multiplied by the vector in all modes but 1.

    See Also
    --------
    ttsv2

    References
    ----------
    Scalable Tensor Methods for Nonuniform Hypergraphs,
    Sinan Aksoy, Ilya Amburg, Stephen Young,
    https://doi.org/10.1137/23M1584472
    """
    a = np.ascontiguousarray(a, dtype=float)
    n = len(node_dict)
    s = np.zeros(n)
    edge_pos = {e: i for i, e in enumerate(edge_dict)}
    edges = [_positions(a, members) for members in edge_dict.values()]
    nodes = list(node_dict)
    memberships = [[] for _ in range(len(a))]
    for node, pos in zip(nodes, _positions(a, nodes)):
        memberships[pos] = [edge_pos[e] for e in node_dict[node]]
    values = _ttsv1(memberships, edges, r, a)
    for node, pos in zip(nodes, _positions(a, nodes)):
        s[node] = values[pos]
    return s


def ttsv2(pair_dict, edge_dict, r, a, n):
    """Computes the tensor times same vector in all modes but 2.

    Parameters
    ----------
    pair_dict : dict
        A dictionary with node pairs as keys and hyperedges they appear in
        as values.
    edge_dict : dict
        A dictionary with edges as keys and nodes which are members as
        values.
    r : int
        maximum hyperedge size
    a : NumPy array
        the vector to multiply the tensor by.
    n : int
        Number of nodes

    Returns
    -------
    Scipy sparse array
        A 2D array, which is the result of the tensor
        multiplied by the vector in all modes but 2.

    See Also
    --------
    ttsv1

    References
    ----------
    Scalable Tensor Methods for Nonuniform Hypergraphs,
    Sinan Aksoy, Ilya Amburg, Stephen Young,
    https://doi.org/10.1137/23M1584472
    """
    from scipy.sparse import coo_array

    a = np.ascontiguousarray(a, dtype=float)
    edge_pos = {e: i for i, e in enumerate(edge_dict)}
    edges = [_positions(a, members) for members in edge_dict.values()]
    keys = list(pair_dict)
    pairs = [
        (tuple(_positions(a, (v1, v2))), [edge_pos[e] for e in pair_dict[(v1, v2)]])
        for v1, v2 in keys
    ]
    values = _ttsv2(pairs, edges, r, a)
    first = np.zeros(len(keys))
    second = np.zeros(len(keys))
    value = np.zeros(len(keys))
    for i, k in enumerate(keys):
        first[i] = k[0]
        second[i] = k[1]
        value[i] = values[i]
    Y = coo_array((value, (first, second)), (n, n))
    return Y + Y.T
