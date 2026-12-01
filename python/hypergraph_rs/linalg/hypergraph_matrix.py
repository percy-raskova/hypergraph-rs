"""Matrices associated to hypergraphs.

XGI parity: ``xgi/linalg/hypergraph_matrix.py``, XGI's code over the library's networks, so each matrix is
XGI's: the same format (``csr_array`` or ``ndarray``, a ``csc_array`` for the sparse intersection profile),
dtype (``int64`` for counts, the weights' dtype when ``incidence_matrix`` is given a ``weight``), structure and
values, and the same index dictionaries. The adjacency matrices are sparse products of the incidence matrix,
as in XGI, so they never hold a dense ``n x n`` array unless ``sparse=False`` asks for one. With the default
weight, ``incidence_matrix`` takes the structure from the Rust core instead of looping in Python; the matrix
is the one XGI's loop builds.

``adjacency_tensor`` takes the nonzero entries from the Rust core and lets numpy allocate the dense tensor,
so that a tensor too large for memory raises numpy's ``MemoryError``. One registered difference (D75): with
no edge of the order asked for, XGI returns integer zeros and an empty index whatever ``normalized`` is;
this returns float zeros when ``normalized`` and the node index, as when there are edges.
"""

from math import factorial
from warnings import catch_warnings, warn

import numpy as np
from scipy.sparse import csr_array

from .._hypergraph_rs_core import Hypergraph, _adjacency_tensor_entries, _incidence_structure

__all__ = [
    "incidence_matrix",
    "adjacency_matrix",
    "intersection_profile",
    "degree_matrix",
    "clique_motif_matrix",
    "adjacency_tensor",
]


def _unit_weight(node, edge, H):
    """XGI's default weight, ``lambda node, edge, H: 1``."""
    return 1


def _unit_incidence(H, order, sparse, index, edge_ids):
    """The incidence matrix of the default weight, from the Rust core's CSR structure.

    XGI builds ``csr_array((data, (rows, cols)))`` from a list of ``1``: a canonical CSR matrix
    (sorted column indices, no duplicates) of dtype ``int64``, with the index dtype scipy picks for
    its shape. ``csr_array((data, indices, indptr))`` picks the index dtype the same way.
    """
    indptr, indices, shape = _incidence_structure(H, order)
    dtype = np.asarray([1]).dtype
    data = np.ones(len(indices), dtype=dtype)
    if sparse:
        I = csr_array((data, indices, indptr), shape=shape, dtype=dtype)
    else:
        I = np.zeros(shape, dtype=dtype)
        I[np.repeat(np.arange(shape[0]), np.diff(indptr)), indices] = data
    if not index:
        return I
    rowdict = dict(enumerate(H.nodes))
    coldict = dict(enumerate(edge_ids))
    return I, rowdict, coldict


def incidence_matrix(H, order=None, sparse=True, index=False, weight=_unit_weight):
    """A function to generate a weighted incidence matrix from a Hypergraph object,
    where the rows correspond to nodes and the columns correspond to edges.

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest
    order: int, optional
        Order of interactions to use. If None (default), all orders are used. If int,
        must be >= 1.
    sparse: bool, default: True
        Specifies whether the output matrix is a scipy sparse matrix or a numpy matrix
    index: bool, default: False
        Specifies whether to output dictionaries mapping the node and edge IDs to
        indices.
    weight: lambda function, default=lambda function outputting 1
        A function specifying the weight, given a node and edge

    Returns
    -------
    I: numpy.ndarray or scipy csr_array
        The incidence matrix, has dimension (n_nodes, n_edges)
    rowdict: dict
        The dictionary mapping indices to node IDs, if index is True
    coldict: dict
        The dictionary mapping indices to edge IDs, if index is True

    """
    node_ids = H.nodes
    edge_ids = H.edges

    if order is not None:
        edge_ids = H.edges.filterby("order", order)
    if not edge_ids or not node_ids:
        if sparse:
            I = csr_array((0, 0), dtype=int)
        else:
            I = np.empty((0, 0), dtype=int)
        return (I, {}, {}) if index else I

    num_edges = len(edge_ids)
    num_nodes = len(node_ids)

    if weight is _unit_weight and isinstance(H, Hypergraph):
        # The library's own path: the structure from the Rust core, the same matrix as the loop
        # below gives (canonical CSR, rows and columns in the network's order, int entries).
        return _unit_incidence(H, order, sparse, index, edge_ids)

    node_dict = dict(zip(node_ids, range(num_nodes)))
    edge_dict = dict(zip(edge_ids, range(num_edges)))

    if index:
        rowdict = {v: k for k, v in node_dict.items()}
        coldict = {v: k for k, v in edge_dict.items()}

    # Compute the non-zero values, row and column indices for the given order
    rows = []
    cols = []
    data = []
    for edge in edge_ids:
        members = H._edge[edge]
        for node in members:
            rows.append(node_dict[node])
            cols.append(edge_dict[edge])
            data.append(weight(node, edge, H))

    # Infer the dtype from the weights so that non-integer weights are not truncated
    dtype = np.asarray(data).dtype if data else int

    # Create the incidence matrix as a CSR matrix
    if sparse:
        I = csr_array((data, (rows, cols)), shape=(num_nodes, num_edges), dtype=dtype)
    else:
        I = np.zeros((num_nodes, num_edges), dtype=dtype)
        I[rows, cols] = data

    return (I, rowdict, coldict) if index else I


def adjacency_matrix(H, order=None, sparse=True, s=1, weighted=False, index=False):
    """
    A function to generate an adjacency matrix (N,N) from a Hypergraph object.

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest
    order: int, optional
        Order of interactions to use. If None (default), all orders are used. If int,
        must be >= 1.
    sparse: bool, default: True
        Specifies whether the output matrix is a scipy sparse matrix or a numpy matrix
    s: int, default: 1
        Specifies the number of overlapping edges to be considered connected.
    weighted: bool
        If True, entry (i, j) [and (j, i)] is the number of edges that connect i and j.
        If False, entry (i, j) [and (j, i] is 1 if i and j share at least one edge
        and 0 otherwise. By default, False.
    index: bool, default: False
        Specifies whether to output disctionaries mapping the node IDs to indices

    Returns
    -------
    if index is True:
        return A, rowdict
    else:
        return A

    Warns
    -----
    warn
        If there are isolated nodes and the matrix is sparse.

    """
    I, rowdict, coldict = incidence_matrix(H, order=order, sparse=sparse, index=True)

    if I.shape == (0, 0):
        if not rowdict:
            A = csr_array((0, 0)) if sparse else np.empty((0, 0))
        if not coldict:
            shape = (H.num_nodes, H.num_nodes)
            A = csr_array(shape, dtype=int) if sparse else np.zeros(shape, dtype=int)
        return (A, {}) if index else A

    A = I.dot(I.T)

    if sparse:
        with catch_warnings(record=True) as w:
            A.setdiag(0)
        if w:
            warn(
                "Forming the adjacency matrix can "
                "be expensive when there are isolated nodes!"
            )
    else:
        np.fill_diagonal(A, 0)

    if not weighted:
        A = (A >= s) * 1
    else:
        A = (A >= s) * A

    if sparse:
        A.eliminate_zeros()

    return (A, rowdict) if index else A


def intersection_profile(H, order=None, sparse=True, index=False):
    """
    A function to generate an intersection profile from a Hypergraph object.

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest
    order: int, optional
        Order of interactions to use. If None (default), all orders are used. If int,
        must be >= 1.
    sparse: bool, default: True
        Specifies whether the output matrix is a scipy sparse matrix or a numpy matrix
    index: bool, default: False
        Specifies whether to output dictionaries mapping the edge IDs to indices

    Returns
    -------
    if index is True:
        return P, rowdict, coldict
    else:
        return P

    """
    eye, _, coldict = incidence_matrix(H, order=order, sparse=sparse, index=True)
    P = eye.T.dot(eye)
    return (P, coldict) if index else P


def degree_matrix(H, order=None, index=False):
    """Returns the degree of each node as an array

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest
    order: int, optional
        Order of interactions to use. If None (default), all orders are used. If int,
        must be >= 1.
    index: bool, default: False
        Specifies whether to output disctionaries mapping the node and edge IDs to
        indices.

    Returns
    -------
    if index is True:
        return K, rowdict
    else:
        return K

    """
    eye, rowdict, _ = incidence_matrix(H, order=order, index=True)

    if eye.shape == (0, 0):
        K = np.zeros(H.num_nodes)
    else:
        K = np.ravel(np.sum(eye, axis=1))  # flatten

    return (K, rowdict) if index else K


def clique_motif_matrix(H, sparse=True, index=False):
    """
    A function to generate a weighted clique motif matrix
    from a Hypergraph object.

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest
    sparse: bool, default: True
        Specifies whether the output matrix is a scipy sparse matrix or a numpy matrix
    index: bool, default: False
        Specifies whether to output dictionaries
        mapping the node and edge IDs to indices

    Returns
    -------
    if index is True:
        return W, rowdict
    else:
        return W

    References
    ----------
    "Higher-order organization of complex networks"
    by Austin Benson, David Gleich, and Jure Leskovic
    https://doi.org/10.1126/science.aad9029

    """
    W, rowdict = adjacency_matrix(H, sparse=sparse, weighted=True, index=True)

    return (W, rowdict) if index else W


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
