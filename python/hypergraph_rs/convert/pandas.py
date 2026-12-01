"""Methods for converting to and from a Pandas dataframe.

XGI parity: ``xgi/convert/pandas.py``, ported over the library's network classes. pandas is an
optional dependency (the ``pandas`` extra): ``from_bipartite_pandas_dataframe`` only reads the
DataFrame it is given, and ``to_bipartite_pandas_dataframe`` imports pandas when called.
Two registered differences: the rows of ``to_bipartite_pandas_dataframe`` give each node's edges
in the network's edge order, as ``to_bipartite_edgelist`` does, where XGI follows the order of a
Python set (D5); and a ``SimplicialComplex`` filled from a DataFrame keeps the edge column's ids
(D67).
"""

from collections import defaultdict

from .._hypergraph_rs_core import to_bipartite_edgelist
from ..core import SimplicialComplex
from ..exception import XGIError
from ..generators import empty_hypergraph

__all__ = ["from_bipartite_pandas_dataframe", "to_bipartite_pandas_dataframe"]


def from_bipartite_pandas_dataframe(
    df, create_using=None, node_column=0, edge_column=1
):
    """Create a hypergraph from a pandas dataframe given
    specified node and edge columns.

    Parameters
    ----------
    df : Pandas dataframe
        A dataframe where specified columns list the node IDs
        and the associated edge IDs
    create_using : Hypergraph constructor, optional
        The hypergraph object to add the data to, by default None
    node_column : hashable, optional
        The column with the node IDs, by default 0
        Can specify names or indices
    edge_column : hashable, optional
        The column with the edge IDs, by default 1
        Can specify names or indices

    Returns
    -------
    Hypergraph object
        The constructed hypergraph

    Raises
    ------
    XGIError
        Raises an error if the user specifies invalid column names
    """
    H = empty_hypergraph(create_using)

    # try to get by labels first
    try:
        d = df[[node_column, edge_column]]
    except KeyError:
        # try to index the labels
        try:
            columns = list(df.columns)
            d = df[[columns[node_column], columns[edge_column]]]
        except (KeyError, TypeError):
            raise XGIError("Invalid columns specified")

    if isinstance(H, SimplicialComplex):
        simplex_list = defaultdict(list)
        for line in d.itertuples(index=False):
            if line[0] not in simplex_list[line[1]]:
                simplex_list[line[1]].append(line[0])

        # Each simplex keeps its id from the edge column, as an edge of a Hypergraph does; XGI
        # numbers them from 0 here (D67).
        H.add_simplices_from(
            (members, edge) for edge, members in simplex_list.items()
        )
    else:
        for line in d.itertuples(index=False):
            node = line[0]
            edge = line[1]
            H.add_node_to_edge(edge, node)

    return H


def to_bipartite_pandas_dataframe(H):
    """Create a two column dataframe from a hypergraph.

    Parameters
    ----------
    H : Hypergraph or Simplicial Complex
        A dataframe where specified columns list the node IDs
        and the associated edge IDs

    Returns
    -------
    Pandas Dataframe object
        A two column dataframe

    Raises
    ------
    XGIError
        Raises an error if the user specifies invalid column names
    """
    try:
        import pandas as pd
    except ImportError as err:
        raise XGIError(
            "to_bipartite_pandas_dataframe requires pandas to be installed (soft dependency)"
        ) from err

    # XGI: ``for id1, members in H._node.items(): for id2 in members``, the nodes in order and
    # each node's edges in the order of its membership set. Here each node's edges come in the
    # network's edge order (D5).
    memberships = defaultdict(list)
    for node, edge in to_bipartite_edgelist(H):
        memberships[node].append(edge)
    data = [[node, edge] for node in H.nodes for edge in memberships.get(node, ())]

    return pd.DataFrame(data, columns=["Node ID", "Edge ID"])
