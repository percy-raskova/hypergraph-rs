"""Methods for converting to/from HIF standard.

XGI parity: ``xgi/convert/hif_dict.py``, ported over the library's network classes. Two
differences, both registered: the records come in the network's own order rather than in the
order of a Python set (D61), and an unknown ``network-type`` raises ``XGIError`` (D63).
"""

import math
from collections import defaultdict

from ..exception import XGIError
from ..utils import IDDict

__all__ = ["to_hif_dict", "from_hif_dict"]

NETWORK_TYPES = ("undirected", "directed", "asc")


def _replace_nan_with_none(d):
    new_dict = {}
    for key, value in d.items():
        if isinstance(value, float) and math.isnan(value):
            new_dict[key] = None
        elif isinstance(value, dict):
            # Recursively handle nested dictionaries
            new_dict[key] = _replace_nan_with_none(value)
        else:
            new_dict[key] = value
    return new_dict


def to_hif_dict(H, convert_nans=False):
    """
    A function to create a dictionary according to the HIF standard from a higher-order network.

    For more information, see the HIF `project <https://github.com/pszufe/HIF_validators>`_.

    Parameters
    ----------
    H: Hypergraph, DiHypergraph, or SimplicialComplex object
        The specified higher-order network
    convert_nans: Bool
        Whether or not to convert attrs with value NaN to None
    Returns
    -------
    defaultdict
        A dict according to the HIF standard.

    Notes
    -----
    The node records (isolated nodes and nodes with attributes) come in the order of
    ``H.nodes``, the edge records (empty edges and edges with attributes) in the order of
    ``H.edges``, and the incidences edge by edge, as ``to_bipartite_edgelist`` gives them. XGI
    lists the node and edge records in the order of a Python set, which for string ids changes
    with ``PYTHONHASHSEED``; the records are the same (D61).
    """
    from ..core import DiHypergraph, Hypergraph, SimplicialComplex
    from . import to_bipartite_edgelist

    def _attrs(attr):
        return _replace_nan_with_none(attr) if convert_nans else attr

    data = defaultdict(list)

    data["metadata"] = {}
    data["metadata"].update(H._net_attr)

    if isinstance(H, SimplicialComplex):
        data["network-type"] = "asc"
    elif isinstance(H, Hypergraph):
        data["network-type"] = "undirected"
    elif isinstance(H, DiHypergraph):
        data["network-type"] = "directed"

    # get node data
    isolates = set(H.nodes.isolates())
    for n in H.nodes:
        attr = H.nodes[n]
        if n in isolates or attr:
            data["nodes"].append(
                IDDict({"node": n}) + ({"attrs": _attrs(attr)} if attr else {})
            )

    empty = set(H.edges.empty())
    for e in H.edges:
        attr = H.edges[e]
        if e in empty or attr:
            data["edges"].append(
                IDDict({"edge": e}) + ({"attrs": _attrs(attr)} if attr else {})
            )

    # hyperedge dict
    if data["network-type"] == "directed":
        _convert_d = lambda d: "tail" if d == "in" else "head"  # noqa: E731
        data["incidences"] = [
            IDDict({"edge": e, "node": n, "direction": _convert_d(d)})
            for n, e, d in to_bipartite_edgelist(H)
        ]
    elif data["network-type"] in {"undirected", "asc"}:
        data["incidences"] = [
            IDDict({"edge": e, "node": n}) for n, e in to_bipartite_edgelist(H)
        ]
    return data


def from_hif_dict(data, nodetype=None, edgetype=None):
    """
    A function to read a dictionary that follows the HIF standard.

    For more information, see the HIF `project <https://github.com/pszufe/HIF_validators>`_.

    Parameters
    ----------
    data: dict
        A dictionary in the hypergraph JSON format
    nodetype: type, optional
        Type that the node IDs will be cast to
    edgetype: type, optional
        Type that the edge IDs will be cast to

    Returns
    -------
    A Hypergraph, SimplicialComplex, or DiHypergraph object
        The loaded network

    Raises
    ------
    XGIError
        If ``network-type`` is not "undirected", "directed" or "asc" (D63).
    """
    from ..core import DiHypergraph, Hypergraph, SimplicialComplex

    def _empty_edge(network_type):
        if network_type in {"asc", "undirected"}:
            return set()
        else:
            return (set(), set())

    def _convert_id(i, idtype):
        if idtype:
            try:
                return idtype(i)
            except ValueError as e:
                raise TypeError(f"Failed to convert ID {i} to type {idtype}.") from e
        else:
            return i

    _convert_d = lambda d: "in" if d == "tail" else "out"  # noqa: E731

    if "network-type" in data:
        network_type = data["network-type"]
    else:
        network_type = "undirected"

    if network_type in {"asc", "undirected"}:
        H = Hypergraph()
    elif network_type == "directed":
        H = DiHypergraph()
    else:
        raise XGIError(
            f"Unknown network-type {network_type!r}: "
            f"it must be one of {', '.join(repr(t) for t in NETWORK_TYPES)}."
        )

    # Import network metadata (`H._net_attr.update(...)` in XGI; the library's `_net_attr` is a
    # copy, so each attribute is set through `H[key]`)
    if "metadata" in data:
        for key, value in data["metadata"].items():
            H[key] = value

    for record in data["incidences"]:
        n = _convert_id(record["node"], nodetype)
        e = _convert_id(record["edge"], edgetype)

        if network_type == "directed":
            d = record["direction"]
            d = _convert_d(d)  # convert from head/tail to in/out
            H.add_node_to_edge(e, n, d)
        else:
            H.add_node_to_edge(e, n)

    # import node attributes if they exist
    if "nodes" in data:
        for record in data["nodes"]:
            n = _convert_id(record["node"], nodetype)
            if "attrs" in record:
                attr = record["attrs"]
            else:
                attr = {}

            if n not in H.nodes:
                H.add_node(n, **attr)
            else:
                H.set_node_attributes({n: attr})

    # import edge attributes if they exist
    if "edges" in data:
        for record in data["edges"]:
            e = _convert_id(record["edge"], edgetype)
            if "attrs" in record:
                attr = record["attrs"]
            else:
                attr = {}
            if e not in H.edges:
                H.add_edge(_empty_edge(network_type), e, **attr)
            else:
                H.set_edge_attributes({e: attr})

    if network_type == "asc":
        H = SimplicialComplex(H)
    return H
