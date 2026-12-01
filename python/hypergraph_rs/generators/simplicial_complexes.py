"""Generators for some simplicial complexes.

All the functions in this module return a SimplicialComplex class.

XGI parity: the flag-complex functions of ``xgi/generators/simplicial_complexes.py``, XGI's code over
the library's ``SimplicialComplex``, so the simplex ids and, for a seed, the random choices are XGI's.
``random_simplicial_complex`` is bound from Rust. networkx is an optional dependency: these functions
take or build a networkx graph, and raise ``XGIError`` naming it when it is missing.
"""

import numpy as np

from ..core import SimplicialComplex
from ..utils import find_triangles
from . import random_simplicial_complex  # bound from the Rust core by the package

__all__ = [
    "flag_complex_d2",
    "random_flag_complex_d2",
    "random_simplicial_complex",
    "random_flag_complex",
    "flag_complex",
]


def _networkx():
    try:
        import networkx as nx
    except ImportError as e:  # pragma: no cover - networkx is installed in the test environment
        from ..exception import XGIError

        raise XGIError(
            "This function requires networkx: install hypergraph-rs[networkx]."
        ) from e
    return nx


def flag_complex(G, max_order=2, ps=None, seed=None):
    """Generate a flag (or clique) complex from a
    NetworkX graph by filling all cliques up to dimension max_order.

    Parameters
    ----------
    G : Networkx Graph

    max_order : int
        maximal dimension of simplices to add to the output simplicial complex
    ps: list of float
        List of probabilities (between 0 and 1) to create a
        hyperedge from a clique, at each order d. For example,
        ps[0] is the probability of promoting any 3-node clique (triangle) to
        a 3-hyperedge.
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    S : SimplicialComplex

    Notes
    -----
    Computing all cliques quickly becomes heavy for large networks. `flag_complex_d2`
    is faster to compute up to order 2.

    See also
    --------
    flag_complex_d2

    """
    from collections import defaultdict

    rng = np.random.default_rng(seed)

    nodes = G.nodes()
    edges = G.edges()

    cliques_to_add = _cliques_to_fill(G, max_order)

    S = SimplicialComplex()
    S.add_nodes_from(nodes)
    S.add_simplices_from(edges)
    if not ps:  # promote all cliques
        S.add_simplices_from(cliques_to_add, max_order=max_order)
        return S

    # store max cliques per order
    cliques_d = defaultdict(list)
    for x in cliques_to_add:
        cliques_d[len(x)].append(x)

    # promote cliques with a given probability
    for i, p in enumerate(ps[: max_order - 1]):
        d = i + 2  # simplex order
        cliques_d_to_add = [el for el in cliques_d[d + 1] if rng.random() <= p]
        S.add_simplices_from(cliques_d_to_add, max_order=max_order)

    return S


def flag_complex_d2(G, p2=None, seed=None):
    """Generate a flag (or clique) complex from a
    NetworkX graph by filling all cliques up to dimension 2.

    Parameters
    ----------
    G : networkx Graph
        Graph to consider
    p2: float
        Probability (between 0 and 1) of filling empty triangles in graph G
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    S : xgi.SimplicialComplex

    Notes
    -----
    Computing all cliques quickly becomes heavy for large networks. This
    is faster than `flag_complex` to compute up to order 2.

    See also
    --------
    flag_complex
    """
    rng = np.random.default_rng(seed)

    nodes = G.nodes()
    edges = G.edges()

    S = SimplicialComplex()
    S.add_nodes_from(nodes)
    S.add_simplices_from(edges)

    triangles_empty = find_triangles(G)

    if p2 is not None:
        triangles = [el for el in triangles_empty if rng.random() <= p2]
    else:
        triangles = triangles_empty

    S.add_simplices_from(triangles)

    return S


def random_flag_complex_d2(N, p, seed=None):
    """Generate a maximal simplicial complex (up to order 2) from a :math:`G_{N,p}`
    Erdős-Rényi random graph.

    This proceeds by filling all empty triangles in the graph with 2-simplices.

    Parameters
    ----------
    N : int
        Number of nodes
    p : float
        Probabilities (between 0 and 1) to create an edge
        between any 2 nodes
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    SimplicialComplex

    Notes
    -----
    Computing all cliques quickly becomes heavy for large networks.

    """
    if (p < 0) or (p > 1):
        raise ValueError("p must be between 0 and 1 included.")

    nx = _networkx()

    G = nx.fast_gnp_random_graph(N, p, seed=seed)

    return flag_complex_d2(G)


def random_flag_complex(N, p, max_order=2, seed=None):
    """Generate a flag (or clique) complex from a
    :math:`G_{N,p}` Erdős-Rényi random graph.

    This proceeds by filling all cliques up to dimension max_order.

    Parameters
    ----------
    N : int
        Number of nodes
    p : float
        Probability (between 0 and 1) to create an edge
        between any 2 nodes
    max_order : int
        maximal dimension of simplices to add to the output simplicial complex
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    SimplicialComplex

    Notes
    -----
    Computing all cliques quickly becomes heavy for large networks.

    """
    if (p < 0) or (p > 1):
        raise ValueError("p must be between 0 and 1 included.")

    nx = _networkx()

    G = nx.fast_gnp_random_graph(N, p, seed=seed)

    nodes = G.nodes()

    cliques = _cliques_to_fill(G, max_order)

    S = SimplicialComplex()
    S.add_nodes_from(nodes)
    S.add_simplices_from(cliques, max_order=max_order)

    return S


def _cliques_to_fill(G, max_order):
    """Return cliques to fill for flag complexes,
    to be passed to `add_simplices_from`.

    This function was written to speedup flag_complex functions
    by avoiding adding redundant faces.

    Parameters
    ----------
    G : networkx Graph
        Graph to consider
    max_order: int or None
        If None, return maximal cliques. If int, return all cliques
        up to max_order.

    Returns
    -------
    cliques : list
        List of cliques

    """
    nx = _networkx()

    if max_order is None:
        cliques = list(nx.find_cliques(G))  # max cliques
    else:  # avoid adding many unnecessary redundant cliques
        cliques = []
        for clique in nx.enumerate_all_cliques(G):  # sorted by size
            if len(clique) == 1:
                continue  # don't add singletons
            if len(clique) <= max_order + 1:
                cliques.append(clique)
            else:
                break  # dont go over whole list if not necessary

    return cliques
