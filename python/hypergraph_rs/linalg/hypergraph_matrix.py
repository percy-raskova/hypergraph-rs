"""Matrices associated to hypergraphs.

XGI parity: ``xgi/linalg/hypergraph_matrix.py``. The matrices other than ``adjacency_tensor`` are
the Rust bindings re-exported, so that this module can be imported as XGI's is.
``adjacency_tensor`` takes the nonzero entries from the Rust core and lets numpy allocate the
dense tensor, so that a tensor too large for memory raises numpy's ``MemoryError``.

One registered difference (D75): with no edge of the order asked for, XGI returns integer zeros
and an empty index whatever ``normalized`` is; this returns float zeros when ``normalized`` and
the node index, as when there are edges.
"""

from math import factorial

import numpy as np

from .._hypergraph_rs_core import (
    _adjacency_tensor_entries,
    adjacency_matrix,
    clique_motif_matrix,
    degree_matrix,
    incidence_matrix,
    intersection_profile,
)

__all__ = [
    "incidence_matrix",
    "adjacency_matrix",
    "intersection_profile",
    "degree_matrix",
    "clique_motif_matrix",
    "adjacency_tensor",
]


def adjacency_tensor(H, order, normalized=True, index=False):
    """
    Compute the order-d adjacency tensor of a hypergraph from its incidence matrix.

    The order-d adjacency tensor B is defined as B[i1, i2, ..., id] = 1 if there exists
    a hyperedge containing nodes (i1, i2, ..., id), and 0 otherwise.

    Parameters
    ----------
    H : xgi.Hypergraph
        The input hypergraph.
    order : int
        The order of interactions to consider.
    normalized: bool, default: True
        Specifies whether to normalize the entries in the tensor
    index: bool, default: False
        Specifies whether to output disctionaries mapping the node IDs to indices

    Returns
    -------
    B : np.ndarray
        Adjacency tensor

    References
    ----------
    Liqun Qi and Ziyan Luo (2017)
    "Tensor Analysis: Spectral Theory and Special Tensors"
    Chapter 1: Introduction
    https://doi.org/10.1137/1.9781611974751.ch1

    Galuppi, F., Mulas, R., & Venturello, L. (2023).
    "Spectral theory of weighted hypergraphs via tensors"
    Linear and Multilinear Algebra, 71(3), 317-347.
    https://doi.org/10.1080/03081087.2022.2030659
    """
    N = H.num_nodes
    dtype = float if normalized else int
    if order < 0:
        # No edge has a negative order; the tensor has order + 1 <= 0 axes.
        B = np.zeros((N,) * max(order + 1, 0), dtype=dtype)
        nodes = list(H.nodes)
    else:
        entries, nodes = _adjacency_tensor_entries(H, order)
        B = np.zeros((N,) * (order + 1), dtype=dtype)
        if len(entries):
            B[tuple(entries.T)] = 1
            if normalized:
                B /= factorial(order)
    return (B, dict(enumerate(nodes))) if index else B
