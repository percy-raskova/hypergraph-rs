"""Algorithms for computing shortest paths in a hypergraph.

XGI parity: ``xgi/algorithms/shortest_path.py``. The breadth-first search runs in the Rust core; the
distances are XGI's: an ``int`` for each node reached (0 for the source), ``numpy.inf`` for each node not
reached, keyed in the network's node order. ``shortest_path_length`` is XGI's generator.
"""

import numpy as np

from .._hypergraph_rs_core import _single_source_shortest_path_length

__all__ = [
    "single_source_shortest_path_length",
    "shortest_path_length",
]


def single_source_shortest_path_length(H, source):
    """
    Returns the distances from source to every other node in hypergraph H.

    Parameters
    ----------
    H : xgi.Hypergraph
        Hypergraph on which to compute the distances. Node indexes must be integers.
    source : int
        Index of the node from which to compute the distance to every other node.

    Returns
    -------
    dists : dict
        Dictionary where keys are node indexes and values are the distances from source.
    """
    return {
        node: int(d) if d != np.inf else np.inf
        for node, d in _single_source_shortest_path_length(H, source).items()
    }


def shortest_path_length(H):
    """
    Returns a generator of tuples (source, dists) where dists is a dictionary
    containing the distances from source to every other node in hypergraph H,
    for all possible source in H.

    Parameters
    ----------
    H : xgi.Hypergraph
        Hypergraph on which to compute the distances. Node indexes must be integers.

    Returns
    -------
    paths : generator of tuples
        Every tuple is of the form (source, dict_of_lengths), for every possible source.
    """

    for source in H.nodes:
        dists = single_source_shortest_path_length(H, source)
        yield (source, dists)
