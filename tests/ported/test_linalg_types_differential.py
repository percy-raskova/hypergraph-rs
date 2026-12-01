"""Differential test of the matrices of ``linalg`` against the real XGI 1.1 (the test-only oracle).

The matrices and Laplacians are XGI's code over the library's networks, so each one is XGI's: the same
type (``csr_array``, ``csc_array`` or ``ndarray``), dtype, index dtypes, stored structure (``indptr``,
``indices``, ``data``) and values bit for bit, the same index dictionaries in the same order, the same
warnings and the same errors. The default-weight incidence matrix takes its structure from the Rust core;
it is checked against XGI's loop (and the library's own loop, reached through a weight equal to XGI's
default) entry for entry. The one registered difference is D1-ripple, checked at the end.
"""

import warnings

import numpy as np
import pytest
from scipy.sparse import issparse

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

NETWORKS = {
    "ints": ("Hypergraph", [[0, 1, 2], [1, 2], [2, 3, 4, 5], [5, 6], [3], [0, 6, 7, 8]]),
    "strings": ("Hypergraph", [["a", "b"], ["b", "c", "d"], ["d", "e"], ["a", "e", "f"]]),
    "edge ids": ("Hypergraph", {"e1": [1, 2, 3], "e2": [3, 4], "x": [4, 5, 1, 6]}),
    "multi-edges": ("Hypergraph", [[1, 2], [1, 2], [2, 3, 4], [4, 1], [2, 3, 4]]),
    "isolated": ("Hypergraph", "isolated"),
    "nodes only": ("Hypergraph", "nodes only"),
    "empty edge": ("Hypergraph", "empty edge"),
    "empty": ("Hypergraph", None),
    "simplicial": ("SimplicialComplex", [[1, 2, 3], [3, 4], [4, 5, 6, 7]]),
}


def _make(lib, key):
    cls, edges = NETWORKS[key]
    if edges is None:
        return lib.Hypergraph()
    if edges == "isolated":
        H = lib.Hypergraph([[1, 2, 3], [3, 4]])
        H.add_nodes_from([10, 11])
        return H
    if edges == "nodes only":
        H = lib.Hypergraph()
        H.add_nodes_from([3, 1, 2])
        return H
    if edges == "empty edge":
        H = lib.Hypergraph([[1, 2, 3], [3, 4]])
        H.add_edge([])
        return H
    return getattr(lib, cls)(edges)


def _same_matrix(ours, theirs):
    assert type(ours) is type(theirs)
    assert ours.dtype == theirs.dtype
    assert ours.shape == theirs.shape
    if issparse(theirs):
        assert ours.format == theirs.format
        assert ours.has_sorted_indices == theirs.has_sorted_indices
        assert ours.has_canonical_format == theirs.has_canonical_format
        for part in ("indptr", "indices", "data"):
            a, b = getattr(ours, part), getattr(theirs, part)
            assert a.dtype == b.dtype, part
            assert np.array_equal(a, b, equal_nan=True), (part, a, b)
    else:
        assert np.array_equal(ours, theirs, equal_nan=True), (ours, theirs)


def _same(ours, theirs):
    """Results of one call: a matrix, or a tuple of a matrix and index dictionaries."""
    if isinstance(theirs, tuple):
        assert isinstance(ours, tuple) and len(ours) == len(theirs)
        _same_matrix(ours[0], theirs[0])
        for a, b in zip(ours[1:], theirs[1:]):
            assert type(a) is type(b)
            assert list(a.items()) == list(b.items())
    else:
        _same_matrix(ours, theirs)


def _call(lib, fname, key, *args, **kwargs):
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        try:
            out = getattr(lib, fname)(_make(lib, key), *args, **kwargs)
        except Exception as e:  # noqa: BLE001 - the error itself is compared
            out = e
    return out, [(w.category, str(w.message)) for w in caught]


def _both(fname, key, *args, **kwargs):
    ours, ours_warnings = _call(hr, fname, key, *args, **kwargs)
    theirs, theirs_warnings = _call(xgi_real, fname, key, *args, **kwargs)
    if isinstance(theirs, Exception):
        assert isinstance(ours, Exception), ours
        assert type(ours).__name__ == type(theirs).__name__
        assert str(ours) == str(theirs)
    else:
        assert not isinstance(ours, Exception), ours
        _same(ours, theirs)
    assert ours_warnings == theirs_warnings


ORDERS = [None, 1, 2, 3]
SPARSE = [True, False]
INDEX = [False, True]


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", ORDERS)
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("index", INDEX)
def test_incidence_matrix(key, order, sparse, index):
    _both("incidence_matrix", key, order=order, sparse=sparse, index=index)


WEIGHTS = {
    "one": lambda node, edge, H: 1,
    "float": lambda node, edge, H: 0.5,
    "edge size": lambda node, edge, H: H.edges.size[edge],
    "bool": lambda node, edge, H: node in H.edges.members(edge),
}


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", [None, 2])
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("weight", list(WEIGHTS))
def test_weighted_incidence_matrix(key, order, sparse, weight):
    _both("incidence_matrix", key, order=order, sparse=sparse, index=True, weight=WEIGHTS[weight])


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", ORDERS)
@pytest.mark.parametrize("sparse", SPARSE)
def test_the_core_structure_is_the_loops_matrix(key, order, sparse):
    """The default weight's matrix (from the Rust core) is the matrix XGI's loop builds here."""
    H = _make(hr, key)
    fast = hr.incidence_matrix(H, order=order, sparse=sparse, index=True)
    loop = hr.incidence_matrix(H, order=order, sparse=sparse, index=True, weight=WEIGHTS["one"])
    _same(fast, loop)


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", ORDERS)
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("s", [1, 2])
@pytest.mark.parametrize("weighted", [False, True])
@pytest.mark.parametrize("index", INDEX)
def test_adjacency_matrix(key, order, sparse, s, weighted, index):
    _both("adjacency_matrix", key, order=order, sparse=sparse, s=s, weighted=weighted, index=index)


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", ORDERS)
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("index", INDEX)
def test_intersection_profile(key, order, sparse, index):
    _both("intersection_profile", key, order=order, sparse=sparse, index=index)


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", ORDERS)
@pytest.mark.parametrize("index", INDEX)
def test_degree_matrix(key, order, index):
    _both("degree_matrix", key, order=order, index=index)


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("index", INDEX)
def test_clique_motif_matrix(key, sparse, index):
    _both("clique_motif_matrix", key, sparse=sparse, index=index)


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("order", [1, 2, 3])
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("rescale", [False, True])
@pytest.mark.parametrize("index", INDEX)
def test_laplacian(key, order, sparse, rescale, index):
    _both("laplacian", key, order=order, sparse=sparse, rescale_per_node=rescale, index=index)


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("orders, weights", [([1, 2], [1.0, 0.5]), ([1, 3], [1, 1]), ([2], [2.0])])
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("rescale", [False, True])
@pytest.mark.parametrize("index", INDEX)
def test_multiorder_laplacian(key, orders, weights, sparse, rescale, index):
    _both(
        "multiorder_laplacian", key, orders, weights, sparse=sparse, rescale_per_node=rescale, index=index
    )


def test_multiorder_laplacian_refuses_mismatched_weights():
    _both("multiorder_laplacian", "ints", [1, 2], [1.0])


D1_RIPPLE = {"empty edge"}


@pytest.mark.parametrize("key", [k for k in NETWORKS if k not in D1_RIPPLE])
@pytest.mark.parametrize("weighted", [False, True])
@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("index", INDEX)
def test_normalized_hypergraph_laplacian(key, weighted, sparse, index):
    _both("normalized_hypergraph_laplacian", key, weighted=weighted, sparse=sparse, index=index)


def test_normalized_hypergraph_laplacian_with_edge_weights():
    def build(lib):
        H = lib.Hypergraph()
        H.add_edge([1, 2, 3], weight=2.5)
        H.add_edge([3, 4], weight=0.25)
        H.add_edge([4, 5, 1])
        return H

    for sparse in SPARSE:
        ours = hr.normalized_hypergraph_laplacian(build(hr), weighted=True, sparse=sparse, index=True)
        theirs = xgi_real.normalized_hypergraph_laplacian(build(xgi_real), weighted=True, sparse=sparse, index=True)
        _same(ours, theirs)


@pytest.mark.parametrize("sparse", SPARSE)
@pytest.mark.parametrize("index", INDEX)
def test_to_incidence_matrix(sparse, index):
    for key in NETWORKS:
        ours = hr.to_incidence_matrix(_make(hr, key), sparse=sparse, index=index)
        theirs = xgi_real.to_incidence_matrix(_make(xgi_real, key), sparse=sparse, index=index)
        _same(ours, theirs)


# --- D1-ripple ------------------------------------------------------------------------------------


@pytest.mark.parametrize("weighted", [False, True])
@pytest.mark.parametrize("sparse", SPARSE)
def test_d1_ripple_an_empty_edge_adds_nothing(weighted, sparse):
    """An empty edge's incidence column is zero, so the Laplacian is the one without it.

    XGI divides by its size of 0: the dense product is NaN everywhere and the sparse one warns.
    Here the matrix is XGI's for the network without the empty edge, bit for bit.
    """
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        ours = hr.normalized_hypergraph_laplacian(_make(hr, "empty edge"), weighted=weighted, sparse=sparse, index=True)
    theirs = xgi_real.normalized_hypergraph_laplacian(
        xgi_real.Hypergraph([[1, 2, 3], [3, 4]]), weighted=weighted, sparse=sparse, index=True
    )
    _same(ours, theirs)
    if not sparse:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            xgi_dense = xgi_real.normalized_hypergraph_laplacian(_make(xgi_real, "empty edge"), sparse=False)
        assert np.isnan(xgi_dense).all()


@pytest.mark.parametrize("sparse", SPARSE)
def test_d1_ripple_only_an_empty_edge_gives_the_empty_laplacian(sparse):
    """No nodes and one empty edge: the Laplacian of the network without nodes, where XGI's product
    of a 0 x 0 incidence matrix with the 1 x 1 edge weights raises ValueError."""

    def only_empty_edge(lib):
        H = lib.Hypergraph()
        H.add_edge([])  # add_edge, as add_edges_from([[]]) raises in XGI (D32)
        return H

    ours = hr.normalized_hypergraph_laplacian(only_empty_edge(hr), sparse=sparse, index=True)
    theirs = xgi_real.normalized_hypergraph_laplacian(xgi_real.Hypergraph(), sparse=sparse, index=True)
    _same(ours, theirs)
    with pytest.raises(ValueError, match="matmul"):
        xgi_real.normalized_hypergraph_laplacian(only_empty_edge(xgi_real), sparse=sparse)
