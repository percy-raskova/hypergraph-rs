"""Differential test of the stats package against the real XGI 1.1 (the test-only oracle).

Every built-in stat of both network kinds is evaluated on the same random networks by both
libraries, and the values, their Python types, the reductions, names, reprs, multi-stats,
`filterby` and the network-level proxies are compared. Registered divergences are compared as
the register says: a weighted degree with a float weight is correctly rounded here (D50), and
Katz centrality gives Python floats (D37) and 0 for a network of singleton edges (D51).
"""

import math
import random

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(12)


def _edges(rng, n_nodes, n_edges, max_size):
    edges = []
    for _ in range(n_edges):
        k = rng.randint(1, max_size)
        edges.append(rng.sample(range(n_nodes), min(k, n_nodes)))
    return edges


def _build(lib, seed, weights):
    rng = random.Random(seed)
    n_nodes = rng.randint(1, 9)
    H = lib.Hypergraph(_edges(rng, n_nodes, rng.randint(0, 8), 4))
    H.add_node(100)  # an isolated node
    for e in list(H.edges):
        w = weights(rng)
        if w is not None:
            H.set_edge_attributes({e: w}, name="w")
    for n in list(H.nodes):
        if rng.random() < 0.5:
            H.set_node_attributes({n: rng.choice(["red", "blue"])}, name="color")
    return H


def _build_directed(lib, seed):
    rng = random.Random(seed)
    n_nodes = rng.randint(2, 9)
    edges = []
    for _ in range(rng.randint(0, 6)):
        tail = rng.sample(range(n_nodes), rng.randint(1, min(3, n_nodes)))
        head = rng.sample(range(n_nodes), rng.randint(1, min(3, n_nodes)))
        edges.append((tail, head))
    D = lib.DiHypergraph(edges)
    for e in list(D.edges):
        if rng.random() < 0.7:
            D.set_edge_attributes({e: rng.randint(1, 5)}, name="w")
    return D


def _int_weights(rng):
    return rng.choice([None, 1, 2, 3])


def _same(a, b):
    """Equal values of the same Python type; NaN equals NaN. An attribute dict is a snapshot
    `dict` here and XGI's live `IDDict` there (a `dict` subclass)."""
    if isinstance(a, dict) or isinstance(b, dict):
        return (
            isinstance(a, dict)
            and isinstance(b, dict)
            and list(a) == list(b)
            and all(_same(a[k], b[k]) for k in a)
        )
    if isinstance(a, (list, tuple)) or isinstance(b, (list, tuple)):
        return type(a) is type(b) and len(a) == len(b) and all(map(_same, a, b))
    if isinstance(a, float) and isinstance(b, float) and math.isnan(a) and math.isnan(b):
        return type(a) is type(b)
    return type(a) is type(b) and a == b


def _same_array(a, b):
    if a.dtype != b.dtype or a.shape != b.shape:
        return False
    if a.dtype.kind == "O":
        return _same(a.tolist(), b.tolist())
    return np.array_equal(a, b, equal_nan=a.dtype.kind in "fc")


# Stats computed by a top-level algorithm that adds in another order than XGI's: the values
# agree to the last few bits, not bit for bit (float parity, as in the algorithms' own tests).
# The simpliciality measures take XGI's floating-point steps, so the local ones agree bit for bit.
ROUNDING = {"two_node_clustering_coefficient"}

NODE_STATS = [
    ("degree", (), {}),
    ("degree", (), {"order": 1}),
    ("degree", (), {"order": 2}),
    ("degree", (), {"weight": "w"}),
    ("degree", (), {"order": 1, "weight": "w"}),
    ("attrs", (), {}),
    ("attrs", ("color",), {}),
    ("attrs", ("color",), {"missing": "none"}),
    ("average_neighbor_degree", (), {}),
    ("clustering_coefficient", (), {}),
    ("local_clustering_coefficient", (), {}),
    ("two_node_clustering_coefficient", (), {}),
    ("two_node_clustering_coefficient", (), {"kind": "max"}),
    ("local_simplicial_fraction", (), {}),
    ("local_edit_simpliciality", (), {}),
    ("local_face_edit_simpliciality", (), {"min_size": 1}),
]

EDGE_STATS = [
    ("order", (), {}),
    ("order", (), {"degree": 1}),
    ("size", (), {}),
    ("size", (), {"degree": 2}),
    ("attrs", (), {}),
    ("attrs", ("w",), {}),
]

REDUCTIONS = ["max", "min", "sum", "mean", "median", "mode", "std", "var", "argmin", "argmax"]


def _close(a, b):
    """`_same`, but floats need only agree to 1e-12 (relative)."""
    assert list(a) == list(b)
    for k in a:
        assert type(a[k]) is type(b[k])
        assert a[k] == pytest.approx(b[k], rel=1e-12, abs=1e-15, nan_ok=True)


def _check_stat(ours, theirs, rounding=False):
    assert ours.name == theirs.name
    assert repr(ours).split("(", 1)[1] == repr(theirs).split("(", 1)[1]
    if rounding:
        _close(ours.asdict(), theirs.asdict())
        return
    assert _same(ours.asdict(), theirs.asdict())
    assert _same(ours.aslist(), theirs.aslist())
    assert _same_array(ours.asnumpy(), theirs.asnumpy())
    numeric = theirs.asnumpy().dtype.kind in "biuf" and len(theirs) > 0
    if not numeric:
        return
    for r in REDUCTIONS:
        with np.errstate(all="ignore"):
            assert _same(getattr(ours, r)(), getattr(theirs, r)()), r
    assert ours.argsort() == theirs.argsort()
    assert ours.argsort(reverse=True) == theirs.argsort(reverse=True)
    assert _same(ours.moment(), theirs.moment())
    assert _same(ours.moment(3), theirs.moment(3))
    for a, b in zip(ours.unique(return_counts=True), theirs.unique(return_counts=True)):
        assert _same_array(a, b)


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("name,args,kwargs", NODE_STATS)
def test_node_stats(seed, name, args, kwargs):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    rounding = name in ROUNDING
    ours, theirs = getattr(H.nodes, name)(*args, **kwargs), getattr(G.nodes, name)(*args, **kwargs)
    _check_stat(ours, theirs, rounding)
    whole = getattr(H, name)(None, *args, **kwargs)
    each = {n: getattr(H, name)(n, *args, **kwargs) for n in H.nodes}
    assert _same(whole, ours.asdict()) and _same(each, whole)
    if not rounding:
        assert _same(whole, getattr(G, name)(None, *args, **kwargs))


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("name,args,kwargs", EDGE_STATS)
def test_edge_stats(seed, name, args, kwargs):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    _check_stat(getattr(H.edges, name)(*args, **kwargs), getattr(G.edges, name)(*args, **kwargs))


@pytest.mark.parametrize("seed", SEEDS)
def test_sub_view_stats(seed):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    h, g = H.nodes.filterby("degree", 1, "geq"), G.nodes.filterby("degree", 1, "geq")
    assert list(h) == list(g)
    _check_stat(h.degree, g.degree)
    _check_stat(h.average_neighbor_degree, g.average_neighbor_degree)
    _check_stat(h.clustering_coefficient, g.clustering_coefficient)


@pytest.mark.parametrize("seed", SEEDS)
def test_centralities(seed):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    if G.num_edges == 0:
        return
    for name in ("clique_eigenvector_centrality", "katz_centrality"):
        # D37: XGI's katz_centrality gives numpy.float64 values, this one Python floats.
        ours, theirs = getattr(H.nodes, name).asdict(), getattr(G.nodes, name).asdict()
        assert list(ours) == list(theirs)
        if name == "katz_centrality" and all(math.isnan(v) for v in theirs.values()):
            # D51: no two nodes share an edge, so every score is 0; XGI divides 0 by 0.
            assert all(v == 0.0 for v in ours.values())
            continue
        for n in theirs:
            assert type(ours[n]) is float and isinstance(theirs[n], float)
            assert ours[n] == pytest.approx(theirs[n], abs=1e-6, nan_ok=True)


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize(
    "stat,val,mode",
    [
        ("degree", 1, "eq"),
        ("degree", 1, "neq"),
        ("degree", 2, "lt"),
        ("degree", 1, "gt"),
        ("degree", 1, "leq"),
        ("degree", 2, "geq"),
        ("degree", (1, 2), "between"),
        ("average_neighbor_degree", 1.5, "geq"),
        ("clustering_coefficient", 0.5, "lt"),
    ],
)
def test_filterby(seed, stat, val, mode):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    assert list(H.nodes.filterby(stat, val, mode)) == list(G.nodes.filterby(stat, val, mode))
    ours = H.nodes.filterby(getattr(H.nodes, stat), val, mode)
    assert list(ours) == list(G.nodes.filterby(stat, val, mode))


@pytest.mark.parametrize("seed", SEEDS)
def test_filterby_attr(seed):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    for args in (("color", "red"), ("color", "red", "neq"), ("color", "x", "eq", "x")):
        assert list(H.nodes.filterby_attr(*args)) == list(G.nodes.filterby_attr(*args))
    for args in (("w", 2), ("w", 2, "geq"), ("w", 1, "eq", 1)):
        assert list(H.edges.filterby_attr(*args)) == list(G.edges.filterby_attr(*args))


@pytest.mark.parametrize("seed", SEEDS)
def test_multi(seed):
    H, G = _build(hr, seed, _int_weights), _build(xgi_real, seed, _int_weights)
    names = ["degree", "average_neighbor_degree", "clustering_coefficient"]
    m = H.nodes.multi(names + [H.nodes.degree(order=1)])
    n = G.nodes.multi(names + [G.nodes.degree(order=1)])
    assert m.name == n.name and repr(m).split("(", 1)[1] == repr(n).split("(", 1)[1]
    assert _same(m.asdict(), n.asdict())
    assert _same(m.asdict(transpose=True), n.asdict(transpose=True))
    assert _same(m.asdict(inner=list), n.asdict(inner=list))
    assert _same(m.aslist(), n.aslist())
    assert _same(m.aslist(inner=dict), n.aslist(inner=dict))
    assert _same(m.aslist(transpose=True), n.aslist(transpose=True))
    assert _same_array(m.asnumpy(), n.asnumpy())


def test_float_weighted_degree_is_correctly_rounded():
    # D50: XGI adds a node's edge weights with `sum` in the order of a set; the binding gives
    # the correctly rounded total (math.fsum), the same whatever the order. Here the exact
    # total 1 + 2**-53 + 2**-106 is just above the midpoint of 1 and the next float up.
    weights = [1.0, 2**-53, 2**-106]
    edges = [[1, 2], [1, 3], [1, 4]]
    H, G = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    for net in (H, G):
        net.set_edge_attributes(dict(enumerate(weights)), name="w")
    assert G.degree(1, weight="w") == 1.0
    assert H.degree(1, weight="w") == math.fsum(weights) == 1.0000000000000002


@pytest.mark.parametrize("seed", SEEDS)
def test_float_weighted_degree_within_rounding(seed):
    def weights(rng):
        return rng.choice([None, 1, 0.5, 0.1, 2.25])

    H, G = _build(hr, seed, weights), _build(xgi_real, seed, weights)
    ours, theirs = H.degree(weight="w"), G.degree(weight="w")
    assert list(ours) == list(theirs)
    for n in theirs:
        assert type(ours[n]) is type(theirs[n])
        assert ours[n] == pytest.approx(theirs[n], rel=1e-15, abs=0)


DIRECTED_NODE_STATS = [
    ("degree", {}),
    ("in_degree", {}),
    ("out_degree", {}),
    ("degree", {"order": 1}),
    ("in_degree", {"order": 2}),
    ("out_degree", {"weight": "w"}),
    ("degree", {"order": 2, "weight": "w"}),
    ("attrs", {}),
]

DIRECTED_EDGE_STATS = [
    ("order", {}),
    ("size", {}),
    ("size", {"degree": 2}),
    ("tail_size", {}),
    ("tail_order", {"degree": 1}),
    ("head_size", {}),
    ("head_order", {}),
    ("head_size", {"degree": 1}),
    ("attrs", {}),
]


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("name,kwargs", DIRECTED_NODE_STATS)
def test_directed_node_stats(seed, name, kwargs):
    D, E = _build_directed(hr, seed), _build_directed(xgi_real, seed)
    _check_stat(getattr(D.nodes, name)(**kwargs), getattr(E.nodes, name)(**kwargs))
    assert _same(getattr(D, name)(**kwargs), getattr(E, name)(**kwargs))


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("name,kwargs", DIRECTED_EDGE_STATS)
def test_directed_edge_stats(seed, name, kwargs):
    D, E = _build_directed(hr, seed), _build_directed(xgi_real, seed)
    _check_stat(getattr(D.edges, name)(**kwargs), getattr(E.edges, name)(**kwargs))


def test_proxy_errors_match():
    H, G = hr.Hypergraph([[1, 2]]), xgi_real.Hypergraph([[1, 2]])
    for net_a, net_b in ((H, G), (hr.DiHypergraph([([1], [2])]), xgi_real.DiHypergraph([([1], [2])]))):
        with pytest.raises(AttributeError) as a:
            net_a.not_a_stat
        with pytest.raises(AttributeError) as b:
            net_b.not_a_stat
        assert str(a.value) == str(b.value)
    with pytest.raises(KeyError) as a:
        H.degree(9)
    with pytest.raises(KeyError) as b:
        G.degree(9)
    assert a.value.args == b.value.args
    with pytest.raises(AttributeError) as a:
        H.nodes.filterby("not_a_stat", 1)
    with pytest.raises(AttributeError) as b:
        G.nodes.filterby("not_a_stat", 1)
    assert str(a.value) == str(b.value)
    with pytest.raises(ValueError) as a:
        H.nodes.filterby("degree", 1, "bogus")
    with pytest.raises(ValueError) as b:
        G.nodes.filterby("degree", 1, "bogus")
    assert str(a.value) == str(b.value)


def test_removed_ids_are_gone_from_stats():
    # Removing a node with strong=True removes its edges; their ids leave the stats too.
    H = hr.Hypergraph([[1, 2], [2, 3]])
    H.remove_node(1, strong=True)
    assert 0 not in H.edges
    assert H.edges.size.asdict() == {1: 2}
    with pytest.raises(KeyError):
        H.size(0)
    D = hr.DiHypergraph([([1], [2]), ([2], [3])])
    D.remove_node(1, strong=True)
    assert 0 not in D.edges
    assert D.edges.size.asdict() == {1: 2}
