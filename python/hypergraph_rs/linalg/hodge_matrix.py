"""Hodge theory matrices associated to hypergraphs.

XGI parity: ``xgi/linalg/hodge_matrix.py``; the matrices are built by the Rust core
(``hypergraph_rs::linalg::hodge``), with each simplex oriented by its members sorted as XGI sorts
them (numbers before strings). The results equal XGI's.

Note that the order of the rows and columns of the
matrices in this module correspond to the order in
which nodes/edges are added to the hypergraph or
simplicial complex. If the node and edge IDs are
able to be sorted, the following is an example to sort
by the node and edge IDs.

>>> import hypergraph_rs as xgi
>>> import pandas as pd
>>> H = xgi.Hypergraph([[1, 2, 3, 7], [4], [5, 6, 7]])
>>> I, nodedict, edgedict = xgi.incidence_matrix(H, sparse=False, index=True)
>>> # Sorting the resulting numpy array:
>>> sortedI = I.copy()
>>> sortedI = sortedI[sorted(nodedict, key=nodedict.get), :]
>>> sortedI = sortedI[:, sorted(edgedict, key=edgedict.get)]
>>> sortedI
array([[1, 0, 0],
       [1, 0, 0],
       [1, 0, 0],
       [0, 1, 0],
       [0, 0, 1],
       [0, 0, 1],
       [1, 0, 1]])
>>> # Indexing a Pandas dataframe by the node/edge IDs
>>> df = pd.DataFrame(I, index=nodedict.values(), columns=edgedict.values())

If the nodes are already sorted, this order can be preserved by adding the nodes
to the hypergraph prior to adding edges. For example,

>>> import hypergraph_rs as xgi
>>> H = xgi.Hypergraph()
>>> H.add_nodes_from(range(1, 8))
>>> H.add_edges_from([[1, 2, 3, 7], [4], [5, 6, 7]])
>>> xgi.incidence_matrix(H, sparse=False)
array([[1, 0, 0],
       [1, 0, 0],
       [1, 0, 0],
       [0, 1, 0],
       [0, 0, 1],
       [0, 0, 1],
       [1, 0, 1]])

"""

from .._hypergraph_rs_core import _boundary_matrix, _hodge_laplacian

__all__ = [
    "boundary_matrix",
    "hodge_laplacian",
]


def _reference_key(e):
    """XGI's reference orientation: numbers before strings, each sorted."""
    return (isinstance(e, str), e)


def _parities(orientations):
    """``{simplex id: reversed}`` from XGI's ``{simplex id: exponent}``: ``(-1) ** o`` is -1
    exactly when ``o`` is odd. ``None`` stays ``None`` (no simplex reversed)."""
    if orientations is None:
        return None
    return {idd: bool(o % 2) for idd, o in orientations.items()}


def _check_complex(S, order):
    """XGI reads ``S._subfaces`` for an order of 2 or more when both the simplices and their faces
    exist, which a ``Hypergraph`` has not: raise the same ``AttributeError``."""
    from ..core import SimplicialComplex

    if order >= 2 and not isinstance(S, SimplicialComplex):
        has_up = S.edges.filterby("order", order)
        has_down = S.edges.filterby("order", order - 1)
        if len(has_up) and len(has_down):
            S._subfaces  # noqa: B018 -- raises AttributeError, as in XGI


def boundary_matrix(S, order=1, orientations=None, index=False):
    """Generate the boundary matrices of an oriented simplicial complex.

    The rows correspond to the (order-1)-simplices and the columns to the
    (order)-simplices.

    Parameters
    ----------
    S: simplicial complex object
        The simplicial complex of interest
    order: int, default: 1
        Specifies the order of the boundary
        matrix to compute
    orientations: dict, default: None
        Dictionary mapping non-singleton simplices
        IDs to their boolean orientation
    index: bool, default: False
        Specifies whether to output dictionaries
        mapping the simplices IDs to indices

    Returns
    -------
    B: numpy.ndarray
        The boundary matrix of the chosen order, has dimension
        (n_simplices of given order - 1, n_simplices of given order)
    rowdict: dict
        The dictionary mapping indices to
        (order-1)-simplices IDs, if index is True
    coldict: dict
        The dictionary mapping indices to
        (order)-simplices IDs, if index is True

    References
    ----------
    "Discrete Calculus"
    by Leo J. Grady and Jonathan R. Polimeni
    https://doi.org/10.1007/978-1-84996-290-2

    """
    _check_complex(S, order)
    B, rows, cols = _boundary_matrix(S, order, _parities(orientations), _reference_key)
    if index:
        return B, dict(enumerate(rows)), dict(enumerate(cols))
    return B


def hodge_laplacian(S, order=1, orientations=None, index=False):
    """
    A function to compute the Hodge Laplacians of an oriented
    simplicial complex.

    Parameters
    ----------
    S: simplicial complex object
        The simplicial complex of interest
    order: int, default: 1
        Specifies the order of the Hodge
        Laplacian matrix to be computed
    orientations: dict, default: None
        Dictionary mapping non-singleton simplices
        IDs to their boolean orientation
    index: bool, default: False
        Specifies whether to output dictionaries
        mapping the simplices IDs to indices

    Returns
    -------
    L_o: numpy.ndarray
        The Hodge Laplacian matrix of the chosen order, has dimension
        (n_simplices of given order, n_simplices of given order)
    matdict: dict
        The dictionary mapping indices to
        (order)-simplices IDs, if index is True

    """
    _check_complex(S, order)
    try:
        _check_complex(S, order + 1)
    except AttributeError:
        # XGI builds the boundary matrix of `order` first, so its KeyError comes first.
        boundary_matrix(S, order, orientations)
        raise
    L, ids = _hodge_laplacian(S, order, _parities(orientations), _reference_key)
    if index:
        return L, dict(enumerate(ids))
    return L
