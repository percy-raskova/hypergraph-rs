"""Functions to randomize hypergraphs

All the functions in this module return a Hypergraph class (i.e. a simple, undirected
hypergraph).

XGI parity: ``xgi/generators/randomizing.py``. ``shuffle_hyperedges`` is XGI's code over the library's
classes with two changes (register D82): a draw that repeats an edge is drawn again, as XGI's check means
to do but never does, and members are drawn by position, so ids keep their type. The same seed gives
XGI's hypergraph whenever XGI's draws repeat no edge and the ids are all numbers or all strings.
``node_swap`` swaps the two nodes in place in each edge of the order asked for, so the edges keep their
ids, positions and attributes; XGI removes and re-adds them, which drops their attributes and moves them
to the end, and with ``order=0`` it swaps in every edge (register D79).
"""

import numpy as np

from ..core import Hypergraph

__all__ = [
    "shuffle_hyperedges",
    "node_swap",
]


def shuffle_hyperedges(S, order, p, seed=None):
    """Shuffle existing hyperedges of order `order` with probability `p`.

    Parameters
    ----------
    S : xgi.Hypergraph
        Hypergraph
    order : int
        Order of hyperedges to shuffle
    p : float
        Probability of shuffling each hyperedge
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    H: xgi.Hypergraph
        Hypergraph with edges of order d shuffled

    Note
    ----
    By shuffling hyperedges in a simplicial complex, it will in general lose
    its "simpliciality" and become a hypergraph.

    References
    ----------
    Zhang, Y.*, Lucas, M.* and Battiston, F., 2023.
    "Higher-order interactions shape collective dynamics differently
    in hypergraphs and simplicial complexes."
    Nature Communications, 14(1), p.1605.
    https://doi.org/10.1038/s41467-023-37190-9

    Example
    -------
    >>> import hypergraph_rs as xgi
    >>> S = xgi.random_simplicial_complex(50, [0.1, 0.01, 0.001], seed=1)
    >>> H = xgi.shuffle_hyperedges(S, order=2, p=0.5)

    """
    from ..algorithms import unique_edge_sizes

    rng = np.random.default_rng(seed)

    if (order + 1) not in unique_edge_sizes(S):
        raise ValueError(f"There is no hyperedge of order {order} is this hypergraph.")
    if (p < 0) or (p > 1):
        raise ValueError("p must be between 0 and 1 included.")

    # convert to Hypergraph to be able to shuffle edges
    if isinstance(S, Hypergraph):
        H = Hypergraph()
        H.add_nodes_from(S.nodes)
        H.add_edges_from(S._edge)
    else:
        H = S.copy()

    nodes = list(S.nodes)
    d_hyperedges = H.edges.filterby("order", order).members(dtype=dict)

    def draw():
        # D82: draw positions, so each id keeps its own object; rng.choice(nodes) would turn a
        # mixed int and str list into numpy strings. The positions are the ones XGI's draw picks.
        return tuple(nodes[i] for i in rng.choice(len(nodes), size=order + 1, replace=False))

    for id_, members in d_hyperedges.items():
        if rng.random() <= p:
            H.remove_edge(id_)
            # D82: compare member sets, so a draw that repeats an edge is redrawn. XGI compares a
            # tuple with sets, which never match.
            existing = list(H._edge.values())
            new_hyperedge = draw()
            while set(new_hyperedge) in existing:
                new_hyperedge = draw()
            H.add_edge(new_hyperedge)

    return H


def node_swap(H, nid1, nid2, order=None):
    """Swap nodes `nid1` and node `nid2` in all edges of order `order`.

    Parameters
    ----------
    H: Hypergraph
        Hypergraph to consider
    nid1: node ID
        ID of first node to swap
    nid2: node ID
        ID of second node to swap
    order: {int, None}, default: None
        If None, consider all orders. If an integer,
        consider edges of that order.

    Returns
    -------
    HH: Hypergraph

    Reference
    ---------
    Zhang, Y.*, Lucas, M.* and Battiston, F., 2023.
    "Higher-order interactions shape collective dynamics differently
    in hypergraphs and simplicial complexes."
    Nature Communications, 14(1), p.1605.
    https://doi.org/10.1038/s41467-023-37190-9

    """
    from ..algorithms import unique_edge_sizes

    # check that node ids are in hypergraph
    if not nid1 in H:
        raise ValueError(f"Node {nid1} is not in hypergraph H")
    if not nid2 in H:
        raise ValueError(f"Node {nid2} is not in hypergraph H")

    if order is not None:
        if (order + 1) not in unique_edge_sizes(H):
            raise ValueError(
                f"There is no hyperedge of order {order} is this hypergraph."
            )

    # get edges of given order (D79: order 0 is the singletons, as for every other order)
    if order is not None:
        edge_dict = H.edges.filterby("order", order).members(dtype=dict)
    else:
        edge_dict = H.edges.members(dtype=dict)

    # check that node ids exist in those edges
    if H.nodes.degree(order=order)[nid1] == 0:
        raise ValueError(
            f"Node {nid1} is not part of any hyperedge of the specified order"
        )
    if H.nodes.degree(order=order)[nid2] == 0:
        raise ValueError(
            f"Node {nid2} is not part of any hyperedge of the specified order"
        )

    HH = H.copy()

    # Swap in place: an edge holding one of the two nodes gains the other, then loses it, so it is
    # never empty and keeps its id, position and attributes. An edge holding both is unchanged.
    for key, members in edge_dict.items():
        has1, has2 = nid1 in members, nid2 in members
        if has1 and not has2:
            HH.add_node_to_edge(key, nid2)
            HH.remove_node_from_edge(key, nid1)
        elif has2 and not has1:
            HH.add_node_to_edge(key, nid1)
            HH.remove_node_from_edge(key, nid2)

    return HH
