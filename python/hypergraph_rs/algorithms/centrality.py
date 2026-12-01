"""Algorithms for computing the centralities of nodes (and edges) in a hypergraph.

XGI parity: ``xgi/algorithms/centrality.py``. The iterations run in the Rust core
(``hypergraph_rs::algorithms::centrality``); this module keeps XGI's signatures and docstrings,
draws XGI's random starts from ``seed`` with numpy, and warns as XGI warns. The H- and
Z-eigenvector centralities use the tensor methods that XGI ports under the Battelle Memorial
Institute license reproduced in ``LICENSE-XGI.md``.

Registered differences: the Z-eigenvector centrality uses the corrected ``ttsv2`` diagonal (D70);
every eigenvector of a matrix is the one of the largest algebraic eigenvalue, never ``-rho`` of a
bipartite graph (D71); edges of about 20 nodes or more get exact Banerjee weights (D72); a single
node scores 1 where XGI raises (D73); ``max_iter=0`` returns the start where XGI raises (D74);
the uniform H-eigenvector centrality leaves singleton edges out, as ``is_uniform`` does (D76);
and the line-vector centrality takes any node ids and counts every edge (D77).
"""

from warnings import warn

import numpy as np

from .._hypergraph_rs_core import (
    _h_eigenvector_centrality,
    _line_vector_centrality,
    _node_edge_centrality,
    _uniform_h_eigenvector_centrality,
    _z_eigenvector_centrality,
    clique_eigenvector_centrality,
    is_connected,
    _katz_centrality,
    is_uniform,
)
from ..exception import XGIError

__all__ = [
    "clique_eigenvector_centrality",
    "h_eigenvector_centrality",
    "z_eigenvector_centrality",
    "node_edge_centrality",
    "line_vector_centrality",
    "katz_centrality",
    "uniform_h_eigenvector_centrality",
]


def _random_start(H, seed):
    """XGI's first iterate, ``default_rng(seed).uniform(size=n)``, drawn only where XGI draws it:
    for a connected network with nodes."""
    if H.num_nodes == 0 or not is_connected(H):
        return None
    return np.random.default_rng(seed).uniform(size=H.num_nodes)


def _warn_unless(converged):
    if not converged:
        warn("Iteration did not converge!")


def node_edge_centrality(
    H,
    f=lambda x: np.power(x, 2),
    g=lambda x: np.power(x, 0.5),
    phi=lambda x: np.power(x, 2),
    psi=lambda x: np.power(x, 0.5),
    max_iter=100,
    tol=1e-6,
):
    r"""Computes the node and edge centralities

    Parameters
    ----------
    H : Hypergraph
        The hypergraph of interest
    f : lambda function, optional
        The function f as described in Tudisco and Higham.
        Must accept a numpy array. By default, :math:`f(x) = x^2`.
    g : lambda function, optional
        The function g as described in Tudisco and Higham.
        Must accept a numpy array. By default, :math`g(x) = \sqrt{x}`.
    phi : lambda function, optional
        The function phi as described in Tudisco and Higham.
        Must accept a numpy array. By default :math:`\phi(x) = x^2`.
    psi : lambda function, optional
        The function psi as described in Tudisco and Higham.
        Must accept a numpy array. By default: :math:`\psi(x) = \sqrt{x}`.
    max_iter : int, optional
        Number of iterations at which the algorithm terminates
        if convergence is not reached. By default, 100.
    tol : float > 0, optional
        The total allowable error in the node and edge centralities.
        By default, 1e-6.

    Returns
    -------
    dict, dict
        The node centrality where keys are node IDs and values are associated
        centralities and the edge centrality where keys are the edge IDs and
        values are associated centralities. The centralities of both the nodes
        and edges are 1-normalized.

    Notes
    -----
    In the paper from which this was taken, it is more general in that it includes
    general functions for both nodes and edges, nodes and edges may be weighted,
    and one can choose different norms for normalization.

    Also accessible via the stats interface: ``H.nodes.node_edge_centrality`` for the
    node component and ``H.edges.node_edge_centrality`` for the edge component.

    References
    ----------
    Node and edge nonlinear eigenvector centrality for hypergraphs,
    Francesco Tudisco & Desmond J. Higham,
    https://doi.org/10.1038/s42005-021-00704-2
    """
    nodes, edges, converged = _node_edge_centrality(H, f, g, phi, psi, max_iter, tol)
    if H.num_nodes == 0 or H.num_edges == 0 or not is_connected(H):
        return nodes, edges  # XGI's NaN path: plain floats
    _warn_unless(converged)
    return (
        {n: np.float64(c) for n, c in nodes.items()},
        {e: np.float64(c) for e, c in edges.items()},
    )


def line_vector_centrality(H):
    """The vector centrality of nodes in the line graph of the hypergraph.

    Parameters
    ----------
    H : Hypergraph
        The hypergraph of interest

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are lists of centralities.

    References
    ----------
    "Vector centrality in hypergraphs", K. Kovalenko, M. Romance, E. Vasilyeva,
    D. Aleja, R. Criado, D. Musatov, A.M. Raigorodskii, J. Flores, I. Samoylenko,
    K. Alfaro-Bittner, M. Perc, S. Boccaletti,
    https://doi.org/10.1016/j.chaos.2022.112397

    """
    c = _line_vector_centrality(H)
    return {n: [np.float64(v) for v in vals] for n, vals in c.items()}


def h_eigenvector_centrality(H, max_iter=100, tol=1e-6, seed=None):
    """Compute the H-eigenvector centrality of a hypergraph.

    The H-eigenvector terminology comes from Qi (2005) which
    defines a "tensor H-eigenpair".

    Parameters
    ----------
    H : Hypergraph
        The hypergraph of interest.
    max_iter : int, optional
        The maximum number of iterations before the algorithm terminates.
        By default, 100.
    tol : float > 0, optional
        The desired convergence tolerance. By default, 1e-6.
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are centralities. The
        centralities are 1-normalized.

    Notes
    -----
    Also accessible via the stats interface as ``H.nodes.h_eigenvector_centrality``.

    See Also
    --------
    clique_eigenvector_centrality
    z_eigenvector_centrality
    uniform_h_eigenvector_centrality

    References
    ----------
    Scalable Tensor Methods for Nonuniform Hypergraphs,
    Sinan Aksoy, Ilya Amburg, Stephen Young,
    https://doi.org/10.1137/23M1584472

    Three Hypergraph Eigenvector Centralities,
    Austin R. Benson,
    https://doi.org/10.1137/18M1203031

    Computing tensor Z-eigenvectors with dynamical systems
    Austin R. Benson and David F. Gleich
    https://doi.org/10.1137/18M1229584

    Liqun Qi
    "Eigenvalues of a real supersymmetric tensor"
    Journal of Symbolic Computation, **40**, *6* (2005).
    https://doi.org/10.1016/j.jsc.2005.05.007.
    """
    start = _random_start(H, seed)
    c, converged = _h_eigenvector_centrality(H, start, max_iter, tol)
    _warn_unless(converged)
    return c


def z_eigenvector_centrality(H, max_iter=100, tol=1e-6):
    """Compute the Z-eigenvector centrality of a hypergraph.

    The Z-eigenvector terminology comes from Qi (2005) which
    defines a "tensor Z-eigenpair".

    Parameters
    ----------
    H : Hypergraph
        The hypergraph of interest.
    max_iter : int, optional
        The maximum number of iterations before the algorithm terminates.
        By default, 100.
    tol : float > 0, optional
        The desired convergence tolerance. By default, 1e-6.

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are centralities. The
        centralities are 1-normalized.

    Raises
    ------
    XGIError
        If the hypergraph is not uniform.

    Notes
    -----
    Also accessible via the stats interface as ``H.nodes.z_eigenvector_centrality``.

    See Also
    --------
    clique_eigenvector_centrality
    h_eigenvector_centrality

    References
    ----------
    Scalable Tensor Methods for Nonuniform Hypergraphs,
    Sinan Aksoy, Ilya Amburg, Stephen Young,
    https://doi.org/10.1137/23M1584472

    Three Hypergraph Eigenvector Centralities,
    Austin R. Benson,
    https://doi.org/10.1137/18M1203031

    Liqun Qi
    "Eigenvalues of a real supersymmetric tensor"
    Journal of Symbolic Computation, **40**, *6* (2005).
    https://doi.org/10.1016/j.jsc.2005.05.007.
    """
    c, converged = _z_eigenvector_centrality(H, max_iter, tol)
    _warn_unless(converged)
    return c


def uniform_h_eigenvector_centrality(H, max_iter=100, tol=1e-6, seed=None):
    """Compute the H-eigenvector centrality of a uniform hypergraph.

    Parameters
    ----------
    H : Hypergraph
        The hypergraph of interest.
    max_iter : int, optional
        The maximum number of iterations before the algorithm terminates.
        By default, 100.
    tol : float > 0, optional
        The desired L2 error in the centrality vector. By default, 1e-6.
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    dict
        Centrality, where keys are node IDs and values are centralities. The
        centralities are 1-normalized.

    Raises
    ------
    XGIError
        If the hypergraph is not uniform.

    See Also
    --------
    clique_eigenvector_centrality

    References
    ----------
    Three Hypergraph Eigenvector Centralities,
    Austin R. Benson,
    https://doi.org/10.1137/18M1203031
    """
    if H.num_nodes and is_connected(H) and not is_uniform(H):
        # XGI checks uniformity before it draws the start.
        raise XGIError("This method is not defined for non-uniform hypergraphs.")
    start = _random_start(H, seed)
    c, converged = _uniform_h_eigenvector_centrality(H, start, max_iter, tol)
    if start is None:
        return c  # empty or disconnected: XGI's plain NaN floats
    _warn_unless(converged)
    return {n: np.float64(v) for n, v in c.items()}


def apply(H, x, g=lambda v, e: np.sum(v[list(e)])):
    """Apply a vector to the hypergraph given a function.

    XGI parity: ``xgi/algorithms/centrality.py::apply``, a public helper outside ``__all__``,
    ported as is. Node ids index ``x`` and the result, so they must be ``0, ..., n - 1``.

    Parameters
    ----------
    H : Hypergraph
        Hypergraph of interest.
    x : 1D numpy array
        1D vector
    g : lambda function, optional
        function to apply. By default, sum.

    Returns
    -------
    1D numpy array
        vector post application
    """
    new_x = np.zeros(H.num_nodes)
    for edge in H.edges.members(dtype=list):
        edge = list(edge)
        # ordered permutations
        for shift in range(len(edge)):
            new_x[edge[shift]] += g(x, edge[shift + 1 :] + edge[:shift])
    return new_x


def katz_centrality(H, cutoff=100):
    r"""Returns the Katz-centrality vector of a non-empty hypergraph H.

    The Katz-centrality measures the relative importance of a node by counting
    how many distinct walks start from it. The longer the walk is the smaller
    its contribution will be (attenuation factor :math:`\alpha`).
    Initially defined for graphs, the Katz-centrality is here generalized to
    hypergraphs using the most basic definition of neighbors: two nodes that
    share an hyperedge.

    Parameters
    ----------
    H : xgi.Hypergraph
        Hypergraph on which to compute the Katz-centralities.
    cutoff : int
        Power at which to stop the series :math:`A + \alpha A^2 + \alpha^2 A^3 + \dots`
        Default value is 100.

    Returns
    -------
    c : dict
        `c` is a dictionary with node IDs as keys and centrality values
        as values. The centralities are 1-normalized.

    Raises
    ------
    XGIError
        If the hypergraph is empty.

    Notes
    -----
    [1] The Katz-centrality is defined as

    .. math::
        c = [(I - \alpha A^{t})^{-1} - I]{\bf 1},

    where :math:`A` is the adjacency matrix of the the (hyper)graph.
    Since :math:`A^{t} = A` for undirected graphs (our case), we have:


    .. math::
        &[I + A + \alpha A^2 + \alpha^2 A^3 + \dots](I - \alpha A^{t})

        & = [I + A + \alpha A^2 + \alpha^2 A^3 + \dots](I - \alpha A)

        & = (I + A + \alpha A^2 + \alpha^2 A^3 + \dots) - A - \alpha A^2

        & - \alpha^2 A^3 - \alpha^3 A^4 - \dots

        & = I

    And :math:`(I - \alpha A^{t})^{-1} = I + A + \alpha A^2 + \alpha^2 A^3 + \dots`
    Thus we can use the power series to compute the Katz-centrality.
    [2] The Katz-centrality of isolated nodes (no hyperedges contains them) is
    zero. The Katz-centrality of an empty hypergraph is not defined.

    Also accessible via the stats interface as ``H.nodes.katz_centrality``.

    References
    ----------
    See https://en.wikipedia.org/wiki/Katz_centrality#Alpha_centrality (visited
    May 20 2023) for a clear definition of Katz centrality.
    """
    # The series runs in the Rust core; the values are XGI's numpy.float64.
    return {n: np.float64(c) for n, c in _katz_centrality(H, cutoff).items()}
