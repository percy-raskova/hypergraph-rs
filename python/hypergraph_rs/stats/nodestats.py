# Ported from XGI 1.1, `xgi/stats/nodestats.py` (https://github.com/xgi-org/xgi, tag v1.1):
# signatures and docstrings are XGI's; the bodies call Rust kernels. XGI is distributed under the
# 3-clause BSD license, reproduced in `hypergraph_rs/LICENSE-XGI.md`.
"""Node statistics.

This module is part of the stats package, and it defines node-level statistics.  That
is, each function defined in this module is assumed to define a node-quantity mapping.
Each callable defined here is accessible via a `Network` object, or a
:class:`~xgi.core.views.NodeView` object.  For more details, see the `tutorial
<https://xgi.readthedocs.io/en/stable/api/tutorials/focus_6.html>`_.

Examples
--------

>>> import hypergraph_rs as xgi
>>> H = xgi.Hypergraph([[1, 2, 3], [2, 3, 4, 5], [3, 4, 5]])
>>> H.degree()
{1: 1, 2: 2, 3: 3, 4: 2, 5: 2}
>>> H.nodes.degree.asdict()
{1: 1, 2: 2, 3: 3, 4: 2, 5: 2}

"""

import numpy as np

from .. import _hypergraph_rs_core as _core
from .. import algorithms as _algorithms

__all__ = [
    "attrs",
    "degree",
    "average_neighbor_degree",
    "local_clustering_coefficient",
    "clustering_coefficient",
    "two_node_clustering_coefficient",
    "clique_eigenvector_centrality",
    "h_eigenvector_centrality",
    "z_eigenvector_centrality",
    "node_edge_centrality",
    "katz_centrality",
    "pos",
]


def attrs(net, bunch, attr=None, missing=None):
    """Access node attributes.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.
    attr : str | None (default)
        If None, return all attributes.  Otherwise, return a single attribute with name
        `attr`.
    missing : Any
        Value to impute in case a node does not have an attribute with name `attr`.
        Default is None.

    Returns
    -------
    dict
        If attr is None, return a nested dict of the form `{node: {"attr": val}}`.
        Otherwise, return a simple dict of the form `{node: val}`.

    Notes
    -----
    When requesting all attributes (i.e. when `attr` is None), no value is imputed.

    Examples
    --------
    >>> import hypergraph_rs as xgi
    >>> H = xgi.Hypergraph([[1, 2, 3], [2, 3, 4, 5], [3, 4, 5]])
    >>> H.add_nodes_from([
    ...         (1, {"color": "red", "name": "horse"}),
    ...         (2, {"color": "blue", "name": "pony"}),
    ...         (3, {"color": "yellow", "name": "zebra"}),
    ...         (4, {"color": "red", "name": "orangutan", "age": 20}),
    ...         (5, {"color": "blue", "name": "fish", "age": 2}),
    ...     ])

    Access all attributes as different types.

    >>> H.nodes.attrs.asdict() # doctest: +NORMALIZE_WHITESPACE
    {1: {'color': 'red', 'name': 'horse'},
     2: {'color': 'blue', 'name': 'pony'},
     3: {'color': 'yellow', 'name': 'zebra'},
     4: {'color': 'red', 'name': 'orangutan', 'age': 20},
     5: {'color': 'blue', 'name': 'fish', 'age': 2}}
    >>> H.nodes.attrs.asnumpy() # doctest: +NORMALIZE_WHITESPACE
    array([{'color': 'red', 'name': 'horse'},
           {'color': 'blue', 'name': 'pony'},
           {'color': 'yellow', 'name': 'zebra'},
           {'color': 'red', 'name': 'orangutan', 'age': 20},
           {'color': 'blue', 'name': 'fish', 'age': 2}],
          dtype=object)

    Access a single attribute as different types.

    >>> H.nodes.attrs('color').asdict()
    {1: 'red', 2: 'blue', 3: 'yellow', 4: 'red', 5: 'blue'}
    >>> H.nodes.attrs('color').aslist()
    ['red', 'blue', 'yellow', 'red', 'blue']

    By default, None is imputed when a node does not have the requested attribute.

    >>> H.nodes.attrs('age').asdict()
    {1: None, 2: None, 3: None, 4: 20, 5: 2}

    Use `missing` to change the imputed value.

    >>> H.nodes.attrs('age', missing=100).asdict()
    {1: 100, 2: 100, 3: 100, 4: 20, 5: 2}

    """
    if isinstance(attr, str) or attr is None:
        return _core._stat_attrs(net, bunch, "node", attr, missing)
    raise ValueError('"attr" must be str or None')


def pos(net, bunch):
    """Node positions.

    Convenience accessor for the ``"pos"`` node attribute, which xgi's drawing
    functions use as node coordinates. Equivalent to ``attrs(net, bunch, "pos")``.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.

    Returns
    -------
    dict
        Maps node id to its ``"pos"`` attribute. Nodes without a ``"pos"``
        attribute map to ``None``.

    See Also
    --------
    attrs
    ~xgi.drawing.draw : Accepts the result of this stat as the ``pos`` argument.

    Examples
    --------
    >>> import hypergraph_rs as xgi
    >>> H = xgi.Hypergraph([[1, 2, 3]])
    >>> H.set_node_attributes({1: (0, 0), 2: (1, 0), 3: (0.5, 1)}, name="pos")
    >>> H.nodes.pos.asdict()
    {1: (0, 0), 2: (1, 0), 3: (0.5, 1)}

    Pass directly to ``xgi.draw``:

    >>> xgi.draw(H, pos=H.nodes.pos.asdict())  # doctest: +SKIP

    """
    return attrs(net, bunch, attr="pos")


def degree(net, bunch, order=None, weight=None):
    """Node degree.

    The degree of a node is the number of edges it belongs to.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.
    order : int | None
        If not None (default), only count the edges of the given order.
    weight : str | None
        If not None, specifies the name of the edge attribute that determines the weight
        of each edge.

    Returns
    -------
    dict

    """
    return _core._stat_degree(
        net, bunch, "all", None if order is None else order + 1, weight
    )


def average_neighbor_degree(net, bunch):
    """Average neighbor degree.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.

    Returns
    -------
    dict

    Examples
    --------
    >>> import hypergraph_rs as xgi, numpy as np
    >>> H = xgi.Hypergraph([[1, 2, 3], [2, 3, 4, 5], [3, 4, 5]])
    >>> np.round(H.nodes.average_neighbor_degree.asnumpy(), 3)
    array([2.5  , 2.   , 1.75 , 2.333, 2.333])

    """
    return _core._stat_average_neighbor_degree(net, bunch)


def clustering_coefficient(net, bunch):
    """Clustering coefficient based on the pairwise projection of the hypergraph.

    See :func:`xgi.algorithms.clustering.clustering_coefficient` for the definition,
    formula, and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.

    Returns
    -------
    dict

    See Also
    --------
    ~xgi.algorithms.clustering.clustering_coefficient
    local_clustering_coefficient
    two_node_clustering_coefficient

    """
    c = _algorithms.clustering_coefficient(net)
    return {n: c[n] for n in c if n in bunch}


def local_clustering_coefficient(net, bunch):
    """Local clustering coefficient based on edge overlap.

    See :func:`xgi.algorithms.clustering.local_clustering_coefficient` for the
    definition and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.

    Returns
    -------
    dict
        keys are node IDs and values are the clustering coefficients.

    See Also
    --------
    ~xgi.algorithms.clustering.local_clustering_coefficient
    clustering_coefficient
    two_node_clustering_coefficient

    """
    c = _algorithms.local_clustering_coefficient(net)
    return {n: c[n] for n in c if n in bunch}


def two_node_clustering_coefficient(net, bunch, kind="union"):
    """Average over all two-node clustering coefficients involving each node.

    See :func:`xgi.algorithms.clustering.two_node_clustering_coefficient` for the
    definition and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.
    kind : str
        The type of two-node clustering coefficient: "union", "min", or "max".
        By default, "union".

    Returns
    -------
    dict
        nodes are keys, clustering coefficients are values.

    See Also
    --------
    ~xgi.algorithms.clustering.two_node_clustering_coefficient
    clustering_coefficient
    local_clustering_coefficient

    """
    c = _algorithms.two_node_clustering_coefficient(net, kind=kind)
    return {n: c[n] for n in c if n in bunch}


def clique_eigenvector_centrality(net, bunch, tol=1e-6):
    """Clique motif eigenvector centrality of a hypergraph.

    See :func:`xgi.algorithms.centrality.clique_eigenvector_centrality` for the
    definition and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The hypergraph of interest.
    bunch : Iterable
        Nodes in `net`.
    tol : float > 0, default: 1e-6
        The desired L2 error in the centrality vector.

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are centralities.

    See Also
    --------
    ~xgi.algorithms.centrality.clique_eigenvector_centrality

    """
    c = _algorithms.clique_eigenvector_centrality(net, tol)
    return {n: c[n] for n in c if n in bunch}


def h_eigenvector_centrality(net, bunch, max_iter=10, tol=1e-6):
    """H-eigenvector centrality of a hypergraph.

    See :func:`xgi.algorithms.centrality.h_eigenvector_centrality` for the definition
    and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The hypergraph of interest.
    bunch : Iterable
        Nodes in `net`.
    max_iter : int, default: 10
        The maximum number of iterations before the algorithm terminates.
    tol : float > 0, default: 1e-6
        The desired L2 error in the centrality vector.

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are centralities.

    See Also
    --------
    ~xgi.algorithms.centrality.h_eigenvector_centrality

    """
    c = _algorithms.h_eigenvector_centrality(net, max_iter, tol)
    return {n: c[n] for n in c if n in bunch}


def z_eigenvector_centrality(net, bunch, max_iter=10, tol=1e-6):
    """Z-eigenvector centrality of a hypergraph.

    See :func:`xgi.algorithms.centrality.z_eigenvector_centrality` for the definition
    and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The hypergraph of interest.
    bunch : Iterable
        Nodes in `net`.
    max_iter : int, default: 10
        The maximum number of iterations before the algorithm terminates.
    tol : float > 0, default: 1e-6
        The desired L2 error in the centrality vector.

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are centralities.

    See Also
    --------
    ~xgi.algorithms.centrality.z_eigenvector_centrality

    """
    c = _algorithms.z_eigenvector_centrality(net, max_iter, tol)
    return {n: c[n] for n in c if n in bunch}


def node_edge_centrality(
    net,
    bunch,
    f=lambda x: np.power(x, 2),
    g=lambda x: np.power(x, 0.5),
    phi=lambda x: np.power(x, 2),
    psi=lambda x: np.power(x, 0.5),
    max_iter=100,
    tol=1e-6,
):
    """Node component of the nonlinear node-edge centrality.

    See :func:`xgi.algorithms.centrality.node_edge_centrality` for the definition,
    parameters, and references.

    Parameters
    ----------
    net : Hypergraph
        The hypergraph of interest.
    bunch : Iterable
        Nodes in `net`.

    Returns
    -------
    dict
        Node centralities.

    See Also
    --------
    ~xgi.algorithms.centrality.node_edge_centrality

    """
    c, _ = _algorithms.node_edge_centrality(net, f, g, phi, psi, max_iter, tol)
    return {n: c[n] for n in c if n in bunch}


def katz_centrality(net, bunch, cutoff=100):
    """Katz centrality of a hypergraph.

    See :func:`xgi.algorithms.centrality.katz_centrality` for the definition, formula,
    and references.

    Parameters
    ----------
    net : xgi.Hypergraph
        The hypergraph of interest.
    bunch : Iterable
        Nodes in `net`.
    cutoff : int
        Power at which to truncate the underlying series. Default 100.

    Returns
    -------
    dict
        Node IDs are keys and centrality values are values (1-normalized).

    Raises
    ------
    XGIError
        If the hypergraph is empty.

    See Also
    --------
    ~xgi.algorithms.centrality.katz_centrality

    """
    c = _algorithms.katz_centrality(net, cutoff=cutoff)
    return {n: c[n] for n in c if n in bunch}


def local_simplicial_fraction(net, bunch, min_size=2, exclude_min_size=True):
    """The local simplicial fraction.

    For each node, computes :func:`xgi.algorithms.simpliciality.simplicial_fraction`
    on the subhypergraph induced by the node and its neighbors.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.
    min_size: int, default: 2
        The minimum hyperedge size to include when
        calculating whether a hyperedge is a simplex
        by counting subfaces.
    exclude_min_size : bool, optional
        Whether to include minimal simplices when counting simplices, by default True

    Returns
    -------
    dict

    See Also
    --------
    ~xgi.algorithms.simpliciality.simplicial_fraction

    References
    ----------
    "The simpliciality of higher-order order networks"
    by Nicholas Landry, Jean-Gabriel Young, and Nicole Eikmeier,
    *EPJ Data Science* **13**, 17 (2024).
    """
    return _core._stat_local_simpliciality(
        net, bunch, "simplicial_fraction", min_size, exclude_min_size
    )


def local_edit_simpliciality(net, bunch, min_size=2, exclude_min_size=True):
    """The local edit simpliciality.

    For each node, computes :func:`xgi.algorithms.simpliciality.edit_simpliciality`
    on the subhypergraph induced by the node and its neighbors.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.
    min_size: int, default: 2
        The minimum hyperedge size to include when
        calculating whether a hyperedge is a simplex
        by counting subfaces.
    exclude_min_size : bool, optional
        Whether to include minimal simplices when counting simplices, by default True

    Returns
    -------
    dict

    See Also
    --------
    ~xgi.algorithms.simpliciality.edit_simpliciality

    References
    ----------
    "The simpliciality of higher-order order networks"
    by Nicholas Landry, Jean-Gabriel Young, and Nicole Eikmeier,
    *EPJ Data Science* **13**, 17 (2024).
    """
    return _core._stat_local_simpliciality(
        net, bunch, "edit_simpliciality", min_size, exclude_min_size
    )


def local_face_edit_simpliciality(net, bunch, min_size=2, exclude_min_size=True):
    """The local face edit simpliciality.

    For each node, computes
    :func:`xgi.algorithms.simpliciality.face_edit_simpliciality` on the subhypergraph
    induced by the node and its neighbors.

    Parameters
    ----------
    net : xgi.Hypergraph
        The network.
    bunch : Iterable
        Nodes in `net`.
    min_size: int, default: 2
        The minimum hyperedge size to include when
        calculating whether a hyperedge is a simplex
        by counting subfaces.
    exclude_min_size : bool, optional
        Whether to include minimal simplices when counting simplices, by default True

    Returns
    -------
    dict

    See Also
    --------
    ~xgi.algorithms.simpliciality.face_edit_simpliciality

    References
    ----------
    "The simpliciality of higher-order order networks"
    by Nicholas Landry, Jean-Gabriel Young, and Nicole Eikmeier,
    *EPJ Data Science* **13**, 17 (2024).
    """
    return _core._stat_local_simpliciality(
        net, bunch, "face_edit_simpliciality", min_size, exclude_min_size
    )
