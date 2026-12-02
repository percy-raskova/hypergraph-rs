"""Global views of a network (mirrors ``xgi/core/globalviews.py``).

XGI parity: ``subhypergraph`` is XGI's function. A Hypergraph or SimplicialComplex goes to the Rust
core (``_hypergraph_rs_core.subhypergraph``); a DiHypergraph runs XGI's code, adding each edge by
its tail and head, where XGI's adds it by its members and raises ``ValueError`` (register D93).
"""

from .. import _hypergraph_rs_core as _core

__all__ = ["subhypergraph"]


def subhypergraph(H, nodes=None, edges=None, keep_isolates=True):
    """View of `H` applying a filter on nodes and edges.

    `subhypergraph_view` provides a read-only view of the induced subhypergraph that
    includes nodes, edges, or both based on what the user specifies. This function
    automatically filters out edges that are not subsets of the nodes. This function may
    create isolated nodes.

    If the user only specifies the nodes to include, the function returns an induced
    subhypergraph on the nodes.

    If the user only specifies the edges to include, the function returns all of the
    nodes and the specified edges.

    If the user specifies both nodes and edges to include in the subhypergraph, then the
    function returns a subhypergraph with the specified nodes and edges from the list of
    specified hyperedges that are induced by the specified nodes.

    XGI parity: ``xgi/core/globalviews.py``. For a DiHypergraph an edge is kept when its tail
    and head are both among the nodes, and is added by its tail and head (register D93).

    Parameters
    ----------
    H : hypergraph.Hypergraph
        A hypergraph
    nodes : list or set, optional
        A list of the nodes desired for the subhypergraph.
        If None (default), uses all the nodes.
    edges : list or set, optional
        A list of the edges desired for the subhypergraph.
        If None (default), uses all the edges.
    keep_isolates : bool, optional
        Whether to keep isolated nodes in the subhypergraph.
        By default, True.

    Returns
    -------
    Hypergraph object
        A read-only hypergraph view of the input hypergraph.

    """
    if not isinstance(H, _core.DiHypergraph):
        return _core.subhypergraph(H, nodes=nodes, edges=edges, keep_isolates=keep_isolates)
    new = _directed_subhypergraph(H, nodes, edges, keep_isolates)
    new.freeze()
    return new


def _directed_subhypergraph(H, nodes=None, edges=None, keep_isolates=True):
    """XGI's ``subhypergraph`` for a DiHypergraph, each edge added by its tail and head, not frozen."""
    new = H.__class__()

    new._net_attr = H._net_attr.copy()
    nodes = set(H.nodes) if nodes is None else (set(nodes) & set(H.nodes))
    edges = set(H.edges) if edges is None else (set(edges) & set(H.edges))

    new.add_nodes_from((uid, attr) for uid, attr in H.nodes.items() if uid in nodes)
    new.add_edges_from(
        (H.edges.dimembers(uid), uid, attr)
        for uid, attr in H.edges.items()
        if uid in edges and set(H.edges.members(uid)).issubset(nodes)
    )

    if not keep_isolates:
        new.remove_nodes_from(new.nodes.isolates())

    return new
