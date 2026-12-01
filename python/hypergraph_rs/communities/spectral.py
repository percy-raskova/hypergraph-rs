"""Community detection via clustering of Laplacian eigenvectors.

XGI parity: ``xgi/communities/spectral.py``, XGI's code over the library's networks: the normalized
Laplacian is XGI's matrix bit for bit, ``eigsh`` gets the same start vector from the same seed, and the
k-means starts from the same centroids and makes the same random draws, so a ``numpy.random.Generator``
seed advances exactly as it does in XGI. The labels are numpy integers, as in XGI.

One registered difference (D88), in ``_kmeans``, which XGI's own tests exercise: XGI's k-means is not
Lloyd's algorithm. It averages every coordinate of a cluster into one scalar (``np.mean`` without an
axis), so each centroid is a point on the diagonal; it compares each assignment with a random initial one
that it never updates, so it nearly always runs ``max_iter`` rounds; with ``k=1`` it labels every node 1
though the clusters begin at 0; and an empty cluster gets a NaN centroid. Here each centroid is the mean
of its cluster per dimension, the loop stops when an assignment repeats the one before it, ``k=1`` labels
every node 0, and each empty cluster takes one of the points farthest from their centroids, the farthest first.
``spectral_clustering`` with ``k`` equal to the number of nodes uses the
full eigendecomposition, where XGI's ``eigsh`` raises ``TypeError``; XGI's documented error for more
clusters than nodes is unchanged.
"""

import numpy as np
from scipy.sparse.linalg import eigsh

from ..exception import XGIError
from ..linalg.laplacian_matrix import normalized_hypergraph_laplacian

__all__ = [
    "spectral_clustering",
]


def spectral_clustering(H, k=2, max_iter=1_000, seed=None):
    """Computes a spectral clustering in :math:`k` partitions of the input
    hypergraph according to the heuristic presented in [1].

    This is done by computing the normalized Laplacian of the input hypergraph
    and then applying :math:`k`-means clustering on the hypergraph vertices
    represented in the :math:`k`-dimensional Euclidian space generated
    by the eigenvectors corresponding to the :math:`k` smallest eigenvalues of the
    normalized Laplacian.

    Parameters
    ----------
    H : Hypergraph
        Hypergraph
    k : int, optional
        Number of clusters to find, default 2.
    max_iter : int, optional.
        Maximum number of cluster updates to compute, default 1,000.
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    dict
        A dictionary mapping node ids to their clusters. Clusters begin at 0.

    Raises
    ------
    XGIError
        If more groups are specified than nodes in the hypergraph.


    References
    ----------
    .. [1] Zhou, D., Huang, J., & Schölkopf, B. (2006).
        Learning with Hypergraphs: Clustering, Classification, and Embedding
        Advances in Neural Information Processing Systems.

    """
    if k > H.num_nodes:
        raise XGIError(
            "The number of desired clusters cannot exceed the number of nodes!"
        )

    # Compute normalize Laplacian and its spectra
    L, rowdict = normalized_hypergraph_laplacian(H, index=True)
    v0 = np.random.default_rng(seed).random(L.shape[0]) if seed is not None else None
    if k >= L.shape[0] and k > 0:
        # D88: every eigenvector, which ARPACK cannot give (it needs k < n).
        evals, eigs = np.linalg.eigh(L.toarray())
    else:
        evals, eigs = eigsh(L, k=k, which="SA", v0=v0)

    # Form metric space representation
    X = np.array(eigs)

    # Apply k-means clustering
    _clusters = _kmeans(X, k, max_iter, seed)

    # Remap to node ids
    clusters = {rowdict[id]: cluster for id, cluster in _clusters.items()}

    return clusters


def _kmeans(X, k, max_iter=1_000, seed=None):
    """Simple k-means clustering of vectors X.

    Uses Forgy method for selecting initial centroids, then Lloyd's iteration: each
    vector goes to its nearest centroid, and each centroid moves to the mean of its
    vectors, until no vector changes cluster or ``max_iter`` rounds have run. The
    clusters left empty take the vectors farthest from their centroids, the farthest
    first, one each.

    Parameters
    ----------
    X : (n, k) array
        Vectors to cluster.
    k : int
        Number of clusters to find.
    max_iter : int, optional.
        Maximum number of cluster updates to compute, default 1,000.
    seed : int, numpy.random.Generator, or None, optional
        The seed for the random number generator. By default, None.

    Returns
    -------
    dict
        A dictionary mapping node ids to their clusters. Clusters begin at 0.
    """
    rng = np.random.default_rng(seed=seed)

    # Handle edge cases
    if k == 1:
        # D88: clusters begin at 0 (XGI labels every node 1).
        return {node_idx: 0 for node_idx in range(X.shape[0])}

    # Initialize stopping criterion
    num_cluster_changes = np.inf
    num_iterations = 0

    # Instantiate random centers
    centroids = rng.choice(X, size=k, replace=False)

    # XGI's random initial clusters. D88: they are drawn, so that a Generator seed advances as
    # in XGI, but the first assignment is compared with nothing: the loop stops when an
    # assignment repeats the one before it.
    for _ in range(X.shape[0]):
        rng.integers(0, k)
    previous_clusters = None

    # Iterate main kmeans computation
    while (num_cluster_changes > 0) and (num_iterations < max_iter):
        # Find nearest centroid to each point
        clusters = dict()
        vectors = {cluster: [] for cluster in range(k)}
        distance_to_own = np.empty(X.shape[0])
        for node, vector in enumerate(X):
            distances = [np.linalg.norm(vector - centroid) for centroid in centroids]
            closest_centroid = np.argmin(distances)
            clusters[node] = closest_centroid
            vectors[closest_centroid].append(vector)
            distance_to_own[node] = distances[closest_centroid]

        # Update centroids. D88: the mean of each dimension (XGI averages every coordinate of
        # the cluster into one number); the empty clusters take the vectors farthest from their
        # centroids, one each, the farthest first (XGI's mean of nothing is NaN).
        farthest = iter(np.argsort(-distance_to_own, kind="stable"))
        centroids = [
            np.mean(vectors[cluster_id], axis=0)
            if vectors[cluster_id]
            else X[next(farthest)]
            for cluster_id in vectors
        ]

        # Update convergence condition. D88: against the previous assignment (XGI compares
        # with its random initial clusters, which it never updates).
        if previous_clusters is not None:
            num_cluster_changes = sum(
                clusters[node] != previous_clusters[node] for node in range(X.shape[0])
            )
        previous_clusters = clusters
        num_iterations += 1

    return clusters
