"""Algorithms related to connected components of a hypergraph.

XGI parity: ``xgi/algorithms/connected.py``. The searches run in the Rust core. ``connected_components``
is XGI's generator, which searches from each node not yet seen, in the network's node order, and yields
each component as it finds it. The package binds the other names before it imports this module, so each
one here is the object the package exports.
"""

from .._hypergraph_rs_core import node_connected_component
from . import (  # noqa: F401
    is_connected,
    largest_connected_component,
    number_connected_components,
    largest_connected_hypergraph,
)

__all__ = [
    "is_connected",
    "connected_components",
    "largest_connected_component",
    "number_connected_components",
    "node_connected_component",
    "largest_connected_hypergraph",
]


def connected_components(H):
    """
    A function to find the connected components of a hypergraph.

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest

    Returns
    -------
    iterable of sets
        An iterator where each entry is a component of the hypergraph.

    See Also
    --------
    is_connected
    number_connected_components
    largest_connected_component
    largest_connected_hypergraph

    Example
    -------
    >>> import xgi
    >>> H = xgi.random_hypergraph(50, [0.1, 0.01], seed=1)
    >>> print([len(component) for component in xgi.connected_components(H)])
    [50]

    """
    seen = set()
    for v in H:
        if v not in seen:
            c = node_connected_component(H, v)
            seen.update(c)
            yield c
