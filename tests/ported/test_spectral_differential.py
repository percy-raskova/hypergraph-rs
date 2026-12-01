"""Differential test of ``spectral_clustering`` against the real XGI 1.1 (the test-only oracle).

The clustering is XGI's code: XGI's normalized Laplacian (bit for bit), ``eigsh`` with the start vector of
the same seed, and a k-means that starts from XGI's centroids and makes XGI's random draws. So the errors,
the label types, the first assignment and the state a ``numpy.random.Generator`` seed is left in are XGI's.
The k-means itself is the registered difference D88: Lloyd's algorithm, where XGI's averages each cluster
into one scalar and never updates its stopping criterion. Its result is checked to be a fixed point of
Lloyd's iteration with independent numpy code.
"""

import warnings

import numpy as np
import pytest
from scipy.sparse.linalg import eigsh

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402
from hypergraph_rs.communities.spectral import _kmeans  # noqa: E402

EDGES = [[1, 2, 3], [3, 4], [4, 5, 6], [6, 1], [7, 8, 1], [8, 9], [9, 10, 2], [10, 7]]


def _random_edges(seed):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", UserWarning)  # XGI's "much slower than fast_random_hypergraph"
        return xgi_real.random_hypergraph(30, [0.12, 0.02], seed=seed).edges.members(dtype=list)


def _outcome(lib, edges, *args, **kwargs):
    try:
        return lib.spectral_clustering(lib.Hypergraph(edges), *args, **kwargs)
    except Exception as e:  # noqa: BLE001 - the error itself is compared
        return e


@pytest.mark.parametrize(
    "edges, k",
    [
        (EDGES, 11),  # more clusters than nodes: XGIError
        (EDGES, 0),  # eigsh's ValueError
        ([], 1),
        ([], 0),
        ([[1, 2], [3]], 4),
    ],
)
def test_errors_are_xgis(edges, k):
    ours, theirs = _outcome(hr, edges, k, seed=1), _outcome(xgi_real, edges, k, seed=1)
    assert isinstance(theirs, Exception) and isinstance(ours, Exception)
    assert type(ours).__name__ == type(theirs).__name__
    assert str(ours) == str(theirs)


def test_isolated_nodes_raise_xgis_error():
    def run(lib):
        H = lib.Hypergraph(EDGES)
        H.add_node(99)
        with pytest.raises(Exception) as info:
            lib.spectral_clustering(H, 2, seed=1)
        return info.value

    ours, theirs = run(hr), run(xgi_real)
    assert type(ours).__name__ == type(theirs).__name__ == "XGIError"
    assert str(ours) == str(theirs)


@pytest.mark.parametrize("k", [2, 3, 4])
@pytest.mark.parametrize("seed", [0, 5, 37])
@pytest.mark.parametrize("net", ["fixed", 1, 2])
def test_the_first_assignment_is_xgis(k, seed, net):
    """One round: the same embedding, the same Forgy centroids, the same nearest centroid."""
    edges = EDGES if net == "fixed" else _random_edges(net)
    ours = hr.spectral_clustering(hr.Hypergraph(edges), k, max_iter=1, seed=seed)
    theirs = xgi_real.spectral_clustering(xgi_real.Hypergraph(edges), k, max_iter=1, seed=seed)
    assert list(ours.items()) == list(theirs.items())
    assert [type(v) for v in ours.values()] == [type(v) for v in theirs.values()]


@pytest.mark.parametrize("k", [1, 2, 3])
def test_a_generator_seed_advances_as_in_xgi(k):
    a, b = np.random.default_rng(11), np.random.default_rng(11)
    hr.spectral_clustering(hr.Hypergraph(EDGES), k, seed=a)
    xgi_real.spectral_clustering(xgi_real.Hypergraph(EDGES), k, seed=b)
    assert a.bit_generator.state == b.bit_generator.state


def _assert_lloyd_fixed_point(X, labels, k):
    """Each vector is nearest to the mean of its own cluster (independent numpy code)."""
    labels = np.array([labels[i] for i in range(len(X))])
    means = {c: X[labels == c].mean(axis=0) for c in set(labels.tolist())}
    for i, x in enumerate(X):
        own = np.linalg.norm(x - means[labels[i]])
        for c, m in means.items():
            assert own <= np.linalg.norm(x - m) + 1e-12, (i, c)


@pytest.mark.parametrize("k", [2, 3, 4])
@pytest.mark.parametrize("seed", [0, 5, 37])
@pytest.mark.parametrize("net", ["fixed", 1, 2, 3])
def test_d88_the_result_is_a_fixed_point_of_lloyds_iteration(k, seed, net):
    edges = EDGES if net == "fixed" else _random_edges(net)
    H = hr.Hypergraph(edges)
    clusters = hr.spectral_clustering(H, k, seed=seed)
    L, rowdict = hr.normalized_hypergraph_laplacian(H, index=True)
    _, X = eigsh(L, k=k, which="SA", v0=np.random.default_rng(seed).random(L.shape[0]))
    labels = {i: clusters[rowdict[i]] for i in range(len(rowdict))}
    _assert_lloyd_fixed_point(X, labels, k)
    assert set(labels.values()) <= set(range(k))
    assert all(type(v) is np.intp for v in labels.values())


def test_d88_k_is_1_labels_every_node_0():
    ours = hr.spectral_clustering(hr.Hypergraph(EDGES), 1, seed=3)
    theirs = xgi_real.spectral_clustering(xgi_real.Hypergraph(EDGES), 1, seed=3)
    assert list(ours) == list(theirs)
    assert set(ours.values()) == {0} and set(theirs.values()) == {1}
    assert all(type(v) is int for v in ours.values())


def test_d88_k_equal_to_the_number_of_nodes_puts_each_node_alone():
    H = hr.Hypergraph(EDGES)
    clusters = hr.spectral_clustering(H, H.num_nodes, seed=4)
    assert sorted(clusters.values()) == list(range(H.num_nodes))
    with pytest.raises(TypeError, match="k >= N"):
        xgi_real.spectral_clustering(xgi_real.Hypergraph(EDGES), H.num_nodes, seed=4)


@pytest.mark.parametrize("seed", range(20))
def test_d88_an_empty_cluster_takes_the_farthest_vector(seed):
    """Equal vectors can both be Forgy centroids; the second cluster is then empty."""
    X = np.array([[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [5.0, 5.0], [5.0, 6.0]])
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        clusters = _kmeans(X, 2, seed=seed)
    assert clusters[0] == clusters[1] == clusters[2] != clusters[3] == clusters[4]


def test_d88_separable_clusters_converge_before_max_iter():
    rng = np.random.default_rng(37)
    X = np.vstack([rng.random((5, 10)), 37 + rng.random((5, 10))])
    # Lloyd's iteration settles in a few rounds; XGI's runs all max_iter rounds.
    assert _kmeans(X, 2, max_iter=10, seed=37) == _kmeans(X, 2, max_iter=1_000, seed=37)
    clusters = _kmeans(X, 2, seed=37)
    assert len({clusters[i] for i in range(5)}) == 1 and len({clusters[i] for i in range(5, 10)}) == 1
    assert clusters[0] != clusters[5]
