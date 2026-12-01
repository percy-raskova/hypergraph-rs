"""Network properties ported from ``xgi/algorithms/properties.py``."""

from collections import defaultdict

# Bound from the Rust core by the package before it imports this module.
from . import (
    degree_counts,
    degree_histogram,
    density,
    edge_neighborhood,
    incidence_density,
    is_possible_order,
    is_uniform,
    max_edge_order,
    num_edges_order,
    unique_edge_sizes,
)

__all__ = [
    "equal",
    "num_edges_order",
    "max_edge_order",
    "is_uniform",
    "is_possible_order",
    "edge_neighborhood",
    "degree_counts",
    "degree_histogram",
    "unique_edge_sizes",
    "density",
    "incidence_density",
]


def equal(H1, H2, compare_edge_ids=True, compare_attrs=True):
    """Evaluates whether two networks are equal.

    If `compare_edge_ids=False`, then only the edges and their
    counts (there might be multi-edges!) are compared. Similarly,
    when comparing edge attributes in this fashion, the sorted list
    of edge attributes associated with each edge is compared.

    XGI parity: ``xgi/algorithms/properties.py``, ported as is, so ids,
    members and attributes compare as the Python objects they are. The only
    change is that ``H._edge`` and ``H._edge_attr`` are read once rather than
    once per edge, because here each read builds a new dict.

    Parameters
    ----------
    H1 : Hypergraph, DiHypergraph, or SimplicialComplex
        Network 1
    H2 : Hypergraph, DiHypergraph, or SimplicialComplex
        Network 2
    compare_edge_ids : bool, optional
        Whether or not to compare edge IDs, by default True
    compare_attrs : bool, optional
        Whether or not to compare attributes, by default True.


    Returns
    -------
    bool
        Whether the two networks are equal
    """
    if compare_edge_ids:
        if H1._edge != H2._edge:
            return False
    else:
        edges1_with_counts = defaultdict(lambda: 0)
        for e in H1.edges.members(dtype=list):
            edges1_with_counts[frozenset(e)] += 1

        edges2_with_counts = defaultdict(lambda: 0)
        for e in H2.edges.members(dtype=list):
            edges2_with_counts[frozenset(e)] += 1
        if edges1_with_counts != edges2_with_counts:
            return False

    if compare_attrs:
        if H1._net_attr != H2._net_attr:
            return False

        if H1._node_attr != H2._node_attr:
            return False

        if compare_edge_ids:
            if H1._edge_attr != H2._edge_attr:
                return False
        else:
            edge_attrs1 = defaultdict(list)
            edges, attrs = H1._edge, H1._edge_attr
            for e in H1.edges:
                edge = edges[e]
                attr = attrs[e]
                edge_attrs1[frozenset(edge)].append(attr)

            edge_attrs2 = defaultdict(list)
            edges, attrs = H2._edge, H2._edge_attr
            for e in H2.edges:
                edge = edges[e]
                attr = attrs[e]
                edge_attrs2[frozenset(edge)].append(attr)

            for e in edge_attrs1:
                if sorted(edge_attrs1[e], key=lambda d: str(d)) != sorted(
                    edge_attrs2[e], key=lambda d: str(d)
                ):
                    return False
    return True
