"""Generate random (non-uniform) hypergraphs.

XGI parity: ``degree_corrected_stochastic_block_model_hypergraph`` of ``xgi/generators/random.py``, XGI's
code over the library's ``Hypergraph`` and ``utils.geometric``, with one change (register D80). XGI moves
to the next candidate edge with ``j += geometric(p)``, which counts the success as well as the failures
before it, so the first candidate and every candidate right after an accepted or rejected one are never
drawn: the incidence probabilities fall short of the model's. The port skips ``geometric(p) - 1``
failures, as the algorithm of Miller and Hagberg that XGI follows does, so each node-edge pair is drawn
with the model's probability. XGI's code with that one change gives, for the same seed, the port's
hypergraph. The other random generators of the module are bound from Rust.
"""

import warnings
from collections import defaultdict

import numpy as np

from ..utils import geometric
from . import (  # bound from the Rust core by the package
    chung_lu_hypergraph,
    fast_random_hypergraph,
    random_hypergraph,
    random_nested_hypergraph,
    simplicial_chung_lu_hypergraph,
    watts_strogatz_hypergraph,
)

__all__ = [
    "fast_random_hypergraph",
    "random_hypergraph",
    "chung_lu_hypergraph",
    "simplicial_chung_lu_hypergraph",
    "degree_corrected_stochastic_block_model_hypergraph",
    "watts_strogatz_hypergraph",
    "random_nested_hypergraph",
]


def degree_corrected_stochastic_block_model_hypergraph(
    k1, k2, g1, g2, omega, seed=None
):
    """A function to generate a Degree-Corrected Stochastic Block Model
    (DCSBM) hypergraph.

    Parameters
    ----------
    k1 : dict
        This is a dictionary where the keys are node ids
        and the values are node degrees.
    k2 : dict
        This is a dictionary where the keys are edge ids
        and the values are edge sizes.
    g1 : dict
        This a dictionary where the keys are node ids
        and the values are the group ids to which the node belongs.
        The keys must match the keys of k1.
    g2 : dict
        This a dictionary where the keys are edge ids
        and the values are the group ids to which the edge belongs.
        The keys must match the keys of k2.
    omega : 2D numpy array
        This is a matrix with entries which specify the number of edges
        between a given node community and edge community.
        The number of rows must match the number of node communities
        and the number of columns must match the number of edge
        communities.
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    Hypergraph

    Warns
    -----
    warnings.warn
        If the sums of the edge sizes and node degrees are not equal, the
        algorithm still runs, but raises a warning.
        Also if the sum of the omega matrix does not match the sum of degrees,
        a warning is raised.

    Notes
    -----
    The sums of k1 and k2 should be the same. If they are not the same, this function
    returns a warning but still runs. The sum of k1 (and k2) and omega should be the
    same. If they are not the same, this function returns a warning but still runs and
    the number of entries in the incidence matrix is determined by the omega matrix.

    Node `u` of group `a` joins edge `v` of group `b` with probability
    ``min(k1[u] * k2[v] * omega[a, b] / (kappa1[a] * kappa2[b]), 1)``, where `kappa1[a]`
    and `kappa2[b]` sum the degrees of group `a` and the sizes of group `b`; a group whose
    degrees or sizes sum to 0 joins nothing. An edge that no node joins is not added.

    References
    ----------
    Implemented by Mirah Shi in HyperNetX and described for bipartite networks by
    Larremore et al. in https://doi.org/10.1103/PhysRevE.90.012805

    Examples
    --------
    >>> import hypergraph_rs as xgi; import random; import numpy as np
    >>> n = 50
    >>> k1 = {i : random.randint(1, n) for i in range(n)}
    >>> k2 = {i : sorted(k1.values())[i] for i in range(n)}
    >>> g1 = {i : random.choice([0, 1]) for i in range(n)}
    >>> g2 = {i : random.choice([0, 1]) for i in range(n)}
    >>> omega = np.array([[n//2, 10], [10, n//2]])
    >>> # H = xgi.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega)

    """
    from .. import empty_hypergraph

    rng = np.random.default_rng(seed)

    # sort dictionary by degree in decreasing order
    node_labels = [n for n, _ in sorted(k1.items(), key=lambda d: d[1], reverse=True)]
    edge_labels = [m for m, _ in sorted(k2.items(), key=lambda d: d[1], reverse=True)]

    # Verify that the sum of node and edge degrees and the sum of node degrees and the
    # sum of community connection matrix differ by less than a single edge.
    if abs(sum(k1.values()) - sum(k2.values())) > 1:
        warnings.warn(
            "The sum of the degree sequence does not match the sum of the size sequence"
        )

    if abs(sum(k1.values()) - np.sum(omega)) > 1:
        warnings.warn(
            "The sum of the degree sequence does not "
            "match the entries in the omega matrix"
        )

    # get indices for each community
    community1_nodes = defaultdict(list)
    for label in node_labels:
        group = g1[label]
        community1_nodes[group].append(label)

    community2_nodes = defaultdict(list)
    for label in edge_labels:
        group = g2[label]
        community2_nodes[group].append(label)

    H = empty_hypergraph()
    H.add_nodes_from(node_labels)

    kappa1 = defaultdict(lambda: 0)
    kappa2 = defaultdict(lambda: 0)
    for idx, g in g1.items():
        kappa1[g] += k1[idx]
    for idx, g in g2.items():
        kappa2[g] += k2[idx]

    for group1 in community1_nodes.keys():
        for group2 in community2_nodes.keys():
            # for each constant probability patch. XGI catches ZeroDivisionError, which a numpy
            # omega entry never raises (it gives inf or nan); a zero total joins nothing.
            denominator = kappa1[group1] * kappa2[group2]
            group_constant = omega[group1, group2] / denominator if denominator else 0

            for u in community1_nodes[group1]:
                j = 0
                v = community2_nodes[group2][j]  # start from beginning every time
                # max probability
                p = min(k1[u] * k2[v] * group_constant, 1)
                while j < len(community2_nodes[group2]):
                    if p != 1:
                        # D80: skip the failures before the next success, not the success too.
                        j += geometric(p, rng=rng) - 1
                    if j < len(community2_nodes[group2]):
                        v = community2_nodes[group2][j]
                        q = min((k1[u] * k2[v]) * group_constant, 1)
                        r = rng.random()
                        if r < q / p:
                            # no duplicates
                            H.add_node_to_edge(v, u)
                        p = q
                        j += 1
    return H
