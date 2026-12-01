"""Methods for converting to and from an incidence matrix.

XGI parity: ``xgi/convert/incidence.py``, ported over the library's network classes. One
registered difference (D47): ``from_incidence_matrix`` reads the matrix, not the way it is stored.
Row ``i`` is node ``i`` and column ``j`` is edge ``j``, in index order, so a row of zeros is an
isolated node and an entry equal to zero (stored or not) is no incidence. XGI walks the stored
entries, so it drops a row of zeros, counts a stored zero as an incidence, and orders nodes and
edges by where their first stored entry falls (a CSC matrix and a CSR matrix of the same values
give differently ordered networks). ``from_incidence_matrix`` is therefore the inverse of
``incidence_matrix`` here: ``incidence_matrix(from_incidence_matrix(I))`` is ``I`` for any 0/1
matrix without a column of zeros.
"""

from scipy.sparse import csc_array

from ..exception import XGIError
from ..generators import empty_hypergraph
from ..linalg import incidence_matrix

__all__ = ["from_incidence_matrix", "to_incidence_matrix"]


def from_incidence_matrix(d, create_using=None, nodelabels=None, edgelabels=None):
    """Create a hypergraph from an incidence matrix

    Parameters
    ----------
    d : numpy array or a scipy sparse arrary
        The incidence matrix where rows specify nodes and columns specify edges.
    create_using : Hypergraph constructor, optional
        The hypergraph object to add the data to, by default None
    nodelabels : list or 1D numpy array, optional
        The ordered list of node IDs to map the indices
        of the incidence matrix to, by default None
    edgelabels : list or 1D numpy array, optional
        The ordered list of edge IDs to map the indices
        of the incidence matrix to, by default None

    Returns
    -------
    Hypergraph object
        The constructed hypergraph

    Raises
    ------
    XGIError
        Raises an error if the specified labels are the wrong dimensions

    See Also
    --------
    ~xgi.linalg.hypergraph_matrix.incidence_matrix
    to_incidence_matrix
    """
    # A copy, so that a CSC input is not changed in place. Summing duplicate entries first means an
    # entry is the matrix's value at that position, and only a nonzero value is an incidence (D47).
    I = csc_array(d, copy=True)
    I.sum_duplicates()
    I.eliminate_zeros()
    n, m = I.shape

    if nodelabels is None:
        nodedict = dict(zip(range(n), range(n)))
    elif nodelabels is not None and len(nodelabels) != n:
        raise XGIError("Node dictionary is the wrong size.")
    else:
        nodedict = dict(zip(range(n), nodelabels))

    if edgelabels is None:
        edgedict = dict(zip(range(m), range(m)))
    elif edgelabels is not None and len(edgelabels) != m:
        raise XGIError("Edge dictionary is the wrong size.")
    else:
        edgedict = dict(zip(range(m), edgelabels))

    H = empty_hypergraph(create_using)

    # Every row is a node, a row of zeros too, in row order; then the edges in column order, each
    # with its members in row order (``sum_duplicates`` sorts the row indices of each column). A
    # column of zeros adds no edge, since a network holds no empty edge. Two columns with the same
    # label are one edge, as in XGI.
    H.add_nodes_from(nodedict[i] for i in range(n))
    indptr, indices = I.indptr, I.indices
    for j in range(m):
        edge = edgedict[j]
        for i in indices[indptr[j] : indptr[j + 1]]:
            H.add_node_to_edge(edge, nodedict[i])

    return H


def to_incidence_matrix(H, sparse=True, index=False):
    """Convert a hypergraph to an incidence matrix.

    Parameters
    ----------
    H : Hypergraph object
        The hypergraph of interest
    sparse : bool, optional
        Whether the constructed incidence matrix
        should be sparse, by default True
    index : bool, optional
        Whether to return the corresponding
        node and edge labels, by default False

    Returns
    -------
    numpy.ndarray or scipy csr_array
        The incidence matrix
    dict
        The dictionary mapping indices to node IDs, if index is True
    dict
        The dictionary mapping indices to edge IDs, if index is True

    See Also
    --------
    ~xgi.linalg.hypergraph_matrix.incidence_matrix
    from_incidence_matrix
    """
    return incidence_matrix(H, sparse=sparse, index=index)
