"""Methods for converting to higher-order network objects.

XGI parity: ``xgi/convert/higher_order_network.py``, ported over the library's network classes.
Three registered differences: each function returns the
network it fills, where XGI returns None for some inputs (D66); ``to_simplicial_complex`` keeps
a hypergraph's network attributes, as every other conversion does (D55); and ``to_dihypergraph``
reads a list or a dict into a DiHypergraph, where XGI builds a Hypergraph from it (D68). A
network's internal mapping (``H._edge`` and its siblings) is read as the dict it is in XGI (D27).

The class constructors hand these functions what they cannot read themselves: an incidence matrix,
a pandas DataFrame, a ``DiHypergraph`` given to ``Hypergraph``, or anything else (which raises
XGI's ``XGIError``).
"""

import sys
from copy import deepcopy

from ..algorithms import max_edge_order
from ..core import DiHypergraph, Hypergraph, SimplicialComplex
from ..core._netdicts import plain
from ..exception import XGIError
from ..generators import empty_dihypergraph, empty_hypergraph, empty_simplicial_complex
from .._hypergraph_rs_core import from_hyperedge_dict, from_hyperedge_list
from .incidence import from_incidence_matrix
from .simplex import from_simplex_dict

__all__ = [
    "to_hypergraph",
    "to_dihypergraph",
    "to_simplicial_complex",
    "cut_to_order",
]


def _copy_net_attr(H, data):
    """XGI's ``H._net_attr = deepcopy(data._net_attr)``."""
    for key in list(H._net_attr):
        del H[key]
    for key, value in deepcopy(data._net_attr).items():
        H[key] = value


def _is_dataframe(data):
    """Whether ``data`` is a pandas DataFrame, without importing pandas: a DataFrame can only
    exist once pandas is imported."""
    pd = sys.modules.get("pandas")
    return pd is not None and isinstance(data, pd.DataFrame)


def _is_incidence_matrix(data):
    """The array types XGI reads as an incidence matrix."""
    from numpy import matrix, ndarray
    from scipy.sparse import (
        coo_array,
        coo_matrix,
        csc_array,
        csc_matrix,
        csr_array,
        csr_matrix,
        lil_array,
        lil_matrix,
    )

    return isinstance(
        data,
        (
            ndarray,
            matrix,
            csr_array,
            csc_array,
            coo_array,
            lil_array,
            csr_matrix,
            csc_matrix,
            coo_matrix,
            lil_matrix,
        ),
    )


def to_hypergraph(data, create_using=None):
    """Make a hypergraph from a known data structure.

    The preferred way to call this is automatically from the class constructor.

    Parameters
    ----------
    data : object to be converted
        Current known types are:
         * a Hypergraph object
         * a SimplicialComplex object
         * a DiHypergraph object: each directed edge (tail, head) is converted
           to an undirected edge containing the union of its tail and head members
         * list-of-iterables
         * dict-of-iterables
         * Pandas DataFrame (bipartite edgelist)
         * numpy matrix
         * numpy ndarray
         * scipy sparse matrix
    create_using : Hypergraph constructor, optional (default=Hypergraph)
        Hypergraph type to create. If hypergraph instance, then cleared before
        populated.

    Returns
    -------
    Hypergraph object
        A hypergraph constructed from the data

    See Also
    --------
    ~xgi.utils.utilities.from_max_simplices : Constructs a hypergraph from the maximal simplices of a simplicial complex.

    """
    data = plain(data)  # a network's internal mapping is a dict in XGI (D27)
    if data is None:
        return empty_hypergraph(create_using)
    elif isinstance(data, (Hypergraph, DiHypergraph)):
        # A simplicial complex is a Hypergraph; a directed edge becomes the union of its tail
        # and head (``DiEdgeView.members``).
        H = empty_hypergraph(create_using)
        H.add_nodes_from((n, attr) for n, attr in data.nodes.items())
        ee = data.edges
        H.add_edges_from((ee.members(e), e, deepcopy(attr)) for e, attr in ee.items())
        _copy_net_attr(H, data)
        return H
    elif isinstance(data, list):
        # edge list
        return from_hyperedge_list(data, create_using)
    elif isinstance(data, dict):
        # edge dict in the form we need
        return from_hyperedge_dict(data, create_using)
    elif _is_dataframe(data):
        from .pandas import from_bipartite_pandas_dataframe

        return from_bipartite_pandas_dataframe(data, create_using)
    elif _is_incidence_matrix(data):
        return from_incidence_matrix(data, create_using)
    else:
        raise XGIError("Input data has unsupported type.")


def to_dihypergraph(data, create_using=None):
    """Make a dihypergraph from a known data structure.

    The preferred way to call this is automatically from the class constructor.

    Parameters
    ----------
    data : object to be converted
        Current known types are:
         * a DiHypergraph object
         * list-of-iterables
         * dict-of-iterables

        .. note::
            Pandas DataFrame, numpy, and scipy sparse inputs are not yet
            implemented and will raise an error.
    create_using : Hypergraph constructor, optional (default=Hypergraph)
        Hypergraph type to create. If hypergraph instance, then cleared before populated.

    Returns
    -------
    Hypergraph object
        A hypergraph constructed from the data

    """
    data = plain(data)  # a network's internal mapping is a dict in XGI (D27)
    if data is None:
        return empty_dihypergraph(create_using)
    elif isinstance(data, DiHypergraph):
        H = empty_dihypergraph(create_using)
        H.add_nodes_from((n, attr) for n, attr in data.nodes.items())
        ee = data.edges
        H.add_edges_from((ee.dimembers(e), e, deepcopy(attr)) for e, attr in ee.items())
        _copy_net_attr(H, data)
        return H
    # XGI hands ``create_using`` on as it is, and ``from_hyperedge_*(data, None)`` builds an
    # undirected Hypergraph; here a list or a dict without ``create_using`` fills a DiHypergraph
    # (D68).
    elif isinstance(data, list):
        # edge list
        return from_hyperedge_list(data, DiHypergraph if create_using is None else create_using)
    elif isinstance(data, dict):
        # edge dict in the form we need
        return from_hyperedge_dict(data, DiHypergraph if create_using is None else create_using)
    else:
        raise XGIError("Input data has unsupported type.")


def to_simplicial_complex(data, create_using=None):
    """Make a hypergraph from a known data structure.
    The preferred way to call this is automatically
    from the class constructor.

    Parameters
    ----------
    data : object to be converted
        Current known types are:
         * a SimplicialComplex object
         * a Hypergraph object
         * list-of-iterables
         * dict-of-iterables
         * Pandas DataFrame (bipartite edgelist)

        .. note::
            Construction from an incidence matrix (numpy ndarray or scipy.sparse
            array) is not yet implemented and will raise an error.
    create_using : Hypergraph graph constructor, optional (default=Hypergraph)
        Hypergraph type to create. If hypergraph instance, then cleared before
        populated.

    Returns
    -------
    Hypergraph object
        A hypergraph constructed from the data

    """
    data = plain(data)  # a network's internal mapping is a dict in XGI (D27)
    if data is None:
        return empty_simplicial_complex(create_using)
    elif isinstance(data, SimplicialComplex):
        H = empty_simplicial_complex(create_using)
        H.add_nodes_from((n, attr) for n, attr in data.nodes.items())
        ee = data.edges
        H.add_simplices_from(
            (ee.members(e), e, deepcopy(attr)) for e, attr in ee.items()
        )
        _copy_net_attr(H, data)
        return H
    elif isinstance(data, Hypergraph):
        H = empty_simplicial_complex(create_using)
        H.add_nodes_from((n, attr) for n, attr in data.nodes.items())
        ee = data.edges
        H.add_simplices_from(
            (ee.members(e), e, deepcopy(attr)) for e, attr in ee.items()
        )
        # XGI leaves a hypergraph's network attributes behind here, and only here (D55).
        _copy_net_attr(H, data)
        return H
    elif isinstance(data, list):
        # edge list
        result = from_hyperedge_list(data, create_using)
        if not isinstance(create_using, SimplicialComplex):
            return to_simplicial_complex(result)
        return result
    elif isinstance(data, dict):
        result = from_simplex_dict(data, create_using)
        if not isinstance(create_using, SimplicialComplex):
            return to_simplicial_complex(result)
        return result
    elif _is_dataframe(data):
        from .pandas import from_bipartite_pandas_dataframe

        result = from_bipartite_pandas_dataframe(data, create_using)
        if not isinstance(create_using, SimplicialComplex):
            return to_simplicial_complex(result)
        return result
    elif _is_incidence_matrix(data):
        raise XGIError(
            "Not implemented: construction of a SimplicialComplex from incidence matrix"
        )
    else:
        raise XGIError("Input data has unsupported type.")


def cut_to_order(H, order):
    """Returns a copy of the higher-order network with edges of order less than or equal to the given order.

    Parameters
    ----------
    H : Hypergraph
        The higher-order network to cut
    order : int
        The order of the edges to keep
    Returns
    -------
    Hypergraph object
        A copy of the higher-order network with edges of order less than or equal to the given order

    """
    _H = H.copy()
    max_order = max_edge_order(H)
    if order > max_order:
        raise XGIError(f"The order must be less than or equal to {max_order}")
    if order != max_order:
        bunch = _H.edges.filterby("order", order, "gt")
        if type(_H) == SimplicialComplex:
            _H.remove_simplex_ids_from(bunch)
        else:
            _H.remove_edges_from(bunch)
    return _H
