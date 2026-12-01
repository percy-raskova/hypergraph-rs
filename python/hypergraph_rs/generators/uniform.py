"""Generate random uniform hypergraphs.

XGI parity: ``uniform_stochastic_block_model`` and ``uniform_planted_partition_model`` of
``xgi/generators/uniform.py``, XGI's code over the library's ``Hypergraph`` and ``utils.geometric``, so
the same seed gives XGI's hypergraph. One change (register D78): a block whose probability is 1 contributes
every tuple of distinct nodes, as the general branch does with a success on every trial; XGI's shortcut for
it builds tuples of whole partitions and raises ``TypeError``. ``uniform_configuration_model`` and
``uniform_erdos_renyi_model`` are bound from Rust.
"""

import itertools
import operator
from functools import reduce

import numpy as np

from ..utils import geometric
from . import uniform_configuration_model, uniform_erdos_renyi_model  # bound by the package

__all__ = [
    "uniform_configuration_model",
    "uniform_stochastic_block_model",
    "uniform_planted_partition_model",
    "uniform_erdos_renyi_model",
]


def uniform_stochastic_block_model(n, m, p, sizes, seed=None):
    r"""Create a uniform hypergraph stochastic block model (HSBM).

    This uses a fast method for generating hyperedges
    so that instead of the algorithm being of complexity
    :math:`\mathcal{O}(N^m)`, it can be as fast as
    :math:`\mathcal{O}(m(N + |E|))`. See the references
    for more details.

    Parameters
    ----------
    n : int
        The number of nodes
    m : int
        The hyperedge size
    p : m-dimensional numpy array
        tensor of probabilities between communities
    sizes : list or 1D numpy array
        The sizes of the community blocks in order
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    Hypergraph
        The constructed SBM hypergraph

    Raises
    ------
    ValueError
        - If the length of sizes and p do not match.
        - If p is not a tensor with every dimension equal
        - If p is not m-dimensional
        - If the entries of p are not in the range [0, 1]
        - If the sum of the vector of sizes does not equal the number of nodes.
    Exception
        If there is an integer overflow error

    See Also
    --------
    uniform_planted_partition_model

    Notes
    -----
    Because XGI only stores edges as sets, when self-loops occur,
    they become smaller edges (for example, the edge (0, 0, 0)
    will be mapped to {0}). However, because this is explicitly
    a *uniform* method, we discard these edges so that this is the case.
    For sparse networks, this is a rare occurrence and this method offers
    an order of magnitude speedup.

    References
    ----------
    Nicholas W. Landry and Juan G. Restrepo,
    "Opinion disparity in hypergraphs with community structure",
    Phys. Rev. E **108**, 034311 (2024).
    https://doi.org/10.1103/PhysRevE.108.034311
    """
    from .. import empty_hypergraph

    # Check if dimensions match
    if len(sizes) != np.size(p, axis=0):
        raise ValueError("'sizes' and 'p' do not match.")
    if len(np.shape(p)) != m:
        raise ValueError("The dimension of p does not match m")
    # Check that p has the same length over every dimension.
    if len(set(np.shape(p))) != 1:
        raise ValueError("'p' must be a square tensor.")
    if np.max(p) > 1 or np.min(p) < 0:
        raise ValueError("Entries of 'p' not in [0, 1].")
    if np.sum(sizes) != n:
        raise ValueError("Sum of sizes does not match n")

    rng = np.random.default_rng(seed)

    node_labels = range(n)
    H = empty_hypergraph()
    H.add_nodes_from(node_labels)

    block_range = range(len(sizes))
    # Split node labels in a partition (list of sets).
    size_cumsum = [sum(sizes[0:x]) for x in range(0, len(sizes) + 1)]
    partition = [
        list(node_labels[size_cumsum[x] : size_cumsum[x + 1]])
        for x in range(0, len(size_cumsum) - 1)
    ]

    for block in itertools.product(block_range, repeat=m):
        if p[block] == 1:
            # D78: every index is a success, as geometric(1) == 1 gives in the branch below; no draw
            # is needed. Tuples with a repeated node are discarded there too.
            for e in itertools.product(*(partition[i] for i in block)):
                e = set(e)
                if len(e) == m:
                    H.add_edge(e)
        elif p[block] > 0:
            partition_sizes = [len(partition[i]) for i in block]
            max_index = reduce(operator.mul, partition_sizes, 1)
            if max_index < 0:
                raise OverflowError("Edge index overflowed integer range.")
            index = geometric(p[block], rng=rng) - 1

            while index < max_index:
                indices = _index_to_edge_partition(index, partition_sizes, m)
                e = {partition[block[i]][indices[i]] for i in range(m)}
                if len(e) == m:
                    H.add_edge(e)
                index += geometric(p[block], rng=rng)
    return H


def uniform_planted_partition_model(n, m, k, epsilon, rho=0.5, seed=None):
    r"""Construct the m-uniform hypergraph planted partition model (m-HPPM)

    This uses a fast method for generating hyperedges
    so that instead of the algorithm being of complexity
    :math:`\mathcal{O}(N^m)`, it can be as fast as
    :math:`\mathcal{O}(m(N + |E|))`. See the references
    for more details.

    Parameters
    ----------
    n : int > 0
        Number of nodes
    m : int > 0
        Hyperedge size
    k : float > 0
        Mean degree
    epsilon : float > 0
        Imbalance parameter
    rho : float between 0 and 1, optional
        The fraction of nodes in community 1, default 0.5
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    Hypergraph
        The constructed m-HPPM hypergraph.

    Raises
    ------
    ValueError
        - If rho is not between 0 and 1
        - If the mean degree is negative.
        - If epsilon is not between 0 and 1

    See Also
    --------
    uniform_stochastic_block_model

    Notes
    -----
    Because XGI only stores edges as sets, when self-loops occur,
    they become smaller edges (for example, the edge (0, 0, 0)
    will be mapped to {0}). However, because this is explicitly
    a *uniform* method, we discard these edges so that this is the case.
    For sparse networks, this is a rare occurrence and this method offers
    an order of magnitude speedup.

    References
    ----------
    Nicholas W. Landry and Juan G. Restrepo,
    "Opinion disparity in hypergraphs with community structure",
    Phys. Rev. E **108**, 034311 (2024).
    https://doi.org/10.1103/PhysRevE.108.034311
    """

    if rho < 0 or rho > 1:
        raise ValueError("The value of rho must be between 0 and 1")
    if k < 0:
        raise ValueError("The mean degree must be non-negative")
    if epsilon < 0 or epsilon > 1:
        raise ValueError("epsilon must be between 0 and 1")

    sizes = [int(rho * n), n - int(rho * n)]

    p = k / (m * n ** (m - 1))
    # ratio of inter- to intra-community edges
    q = rho**m + (1 - rho) ** m
    r = 1 / q - 1
    p_in = (1 + r * epsilon) * p
    p_out = (1 - epsilon) * p

    p = p_out * np.ones([2] * m)
    p[tuple([0] * m)] = p_in
    p[tuple([1] * m)] = p_in

    return uniform_stochastic_block_model(n, m, p, sizes, seed=seed)


def _index_to_edge_partition(index, partition_sizes, m):
    """Generate a hyperedge from an index given the
    number of nodes, size of hyperedges, and community sizes.

    Imagine that there is a hypergraph with 10 nodes, an edge size of 3,
    and two communities, the first of size 8 and the second of size 2.
    We start out by specifying which community each node belongs to
    and index into each community. For example, suppose the nodes
    belong to communities 1, 1, and 2. Thene write out each edge
    (allowing duplicate entries) incrementing the last entry first,
    followed by the second-to-last entry and so on, with each edge
    corresponding to an index starting at zero. For example, (0, 0, 0) has index 0,
    (0, 0, 1) has index 1, (0, 1, 0) has index 2, (0, 1, 1) has index 3,
    (0, 2, 0) has index 4, and so on. These are indices in each partition,
    however, and we need the original labels of each node in each partition
    to recover the nodes in each edge.

    Parameters
    ----------
    index : int > 0
        The index of the hyperedge in the list of all possible hyperedges.
    partition_sizes : list or numpy array
        The sizes of the partitions to which the nodes belong.
    m : int > 0
        The hyperedge size.

    Returns
    -------
    list
        The indices in each partition to which that index corresponds

    See Also
    --------
    _index_to_edge_prod
    _index_to_edge_comb

    """
    try:
        return [
            int(index // np.prod(partition_sizes[r + 1 :]) % partition_sizes[r])
            for r in range(m)
        ]
    except KeyError as e:
        raise ValueError("Invalid parameters") from e
