"""Generators for some classic hypergraphs (mirrors xgi/generators/classic.py).

``empty_hypergraph`` and the other classic generators are bound from Rust; ``empty_dihypergraph``
and ``empty_simplicial_complex`` are XGI's own code over ``_empty_network``, which the Rust
binding (``network.rs::empty_network``) implements the same way.
"""

# Bound from the Rust core by the package before it imports this module.
from . import complement, complete_hypergraph, empty_hypergraph, trivial_hypergraph

__all__ = [
    "empty_hypergraph",
    "empty_dihypergraph",
    "empty_simplicial_complex",
    "trivial_hypergraph",
    "complete_hypergraph",
    "complement",
]


def _empty_network(create_using, default):
    """Return an empty network.

    XGI's code, but for one test: ``_node`` and ``_node_in`` are properties of the library's
    classes, so a class has them too, and only an instance that has them is cleared (as
    ``network.rs::empty_network`` does).

    See Also
    --------
    empty_hypergraph
    empty_simplicial_complex

    """
    if create_using is None:
        H = default()
    elif not isinstance(create_using, type) and (
        hasattr(create_using, "_node") or hasattr(create_using, "_node_in")
    ):
        # create_using is a Hypergraph object
        create_using.clear()
        H = create_using
    else:
        # try create_using as constructor
        H = create_using()
    return H


def empty_dihypergraph(create_using=None, default=None):
    """Returns the empty dihypergraph with zero nodes and edges.

    Parameters
    ----------
    create_using : DiHypergraph Instance, Constructor or None
        If None, use the `default` constructor.
        If a constructor, call it to create an empty dihypergraph.
    default : DiHypergraph constructor (default None)
        The constructor to use if create_using is None.
        If None, then xgi.Hypergraph is used.

    Returns
    -------
    Hypergraph object
        An empty hypergraph

    See also
    --------
    empty_simplicial_complex
    trivial_hypergraph

    Examples
    --------
    >>> import hypergraph_rs as xgi
    >>> H = xgi.empty_dihypergraph()
    >>> H.num_nodes, H.num_edges
    (0, 0)

    """
    from ..core import DiHypergraph

    if default is None:
        default = DiHypergraph
    return _empty_network(create_using, default)


def empty_simplicial_complex(create_using=None, default=None):
    """Returns the empty simplicial complex with zero nodes and simplices.

    Parameters
    ----------
    create_using : SimplicialComplex Instance, Constructor or None
        If None, use the `default` constructor.
        If a constructor, call it to create an empty simplicial complex.
    default : SimplicialComplex constructor (default None)
        The constructor to use if create_using is None.
        If None, then xgi.SimplicialComplex is used.

    Returns
    -------
    SimplicialComplex
        An empty simplicial complex.

    See also
    --------
    empty_hypergraph
    trivial_hypergraph

    Examples
    --------
    >>> import hypergraph_rs as xgi
    >>> H = xgi.empty_simplicial_complex()
    >>> H.num_nodes, H.num_edges
    (0, 0)

    """
    from ..core import SimplicialComplex

    if default is None:
        default = SimplicialComplex
    return _empty_network(create_using, default)
