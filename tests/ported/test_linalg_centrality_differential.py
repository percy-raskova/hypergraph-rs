"""Differential test of the Hodge matrices, the adjacency tensor, the tensor products and the spectral
centralities against the real XGI 1.1 (the test-only oracle), and against the definitions.

Random connected hypergraphs (nonuniform, and 2-, 3- and 4-uniform) and simplicial complexes, with
integer, string and mixed ids, go through both libraries. Where the libraries run the same arithmetic the
results agree to rounding: the Hodge matrices and the adjacency tensor exactly, the h-, uniform h- and
node-edge centralities to 1e-12 (the same random start is drawn from the same seed), the tensor products to
1e-12 relative. Where XGI's answer is approximate the tolerance is XGI's: the Z-eigenvector centrality's inner
eigensolver runs to 1e-5 (``eigsh(tol=1e-5)``), networkx's eigenvector centrality to 1e-6.

The tensor products are also checked against the Banerjee adjacency tensor built entry by entry with exact
weights, which is how D70 and D72 are told apart from rounding. Registered divergences are checked as the
register states them: D70 (the ``ttsv2`` diagonal), D71 (the Perron vector on a bipartite graph), D72 (exact
Banerjee weights), D73 (a single node), D74 (``max_iter=0``), D75 (an adjacency tensor with no edge of the
order), D76 (singleton edges in the uniform H-eigenvector centrality) and D77 (the line-vector centrality's
ids and duplicate edges).
"""

import math
import random
import warnings
from itertools import product

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(15)
KINDS = {"nonuniform": (2, 3, 4, 5), "2-uniform": (2,), "3-uniform": (3,), "4-uniform": (4,)}


# --- random networks ------------------------------------------------------------------------------


def _connected_edges(rng, n, sizes):
    """Random edges with sizes from ``sizes`` on nodes 0..n-1, added until the hypergraph is connected."""
    parent = list(range(n))

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    components, edges = n, []
    while components > 1:
        e = rng.sample(range(n), rng.choice(sizes))
        edges.append(e)
        for v in e[1:]:
            a, b = find(e[0]), find(v)
            if a != b:
                parent[a] = b
                components -= 1
    return edges


def _networks(kind, seed, distinct=False):
    """The same connected hypergraph in both libraries; node ids 0..n-1 in a random insertion order."""
    rng = random.Random(seed * 31 + len(kind))
    sizes = KINDS[kind]
    n = rng.randint(max(sizes) + 1, 9)
    edges = _connected_edges(rng, n, sizes)
    if distinct:
        seen, unique = set(), []
        for e in edges:
            if frozenset(e) not in seen:
                seen.add(frozenset(e))
                unique.append(e)
        edges = unique
    return hr.Hypergraph(edges), xgi_real.Hypergraph(edges), edges


def _is_bipartite(edges):
    color = {}
    adjacency = {}
    for u, v in edges:
        adjacency.setdefault(u, []).append(v)
        adjacency.setdefault(v, []).append(u)
    for start in adjacency:
        if start in color:
            continue
        color[start] = 0
        stack = [start]
        while stack:
            u = stack.pop()
            for v in adjacency[u]:
                if v not in color:
                    color[v] = 1 - color[u]
                    stack.append(v)
                elif color[v] == color[u]:
                    return False
    return True


def _run(fn):
    """``fn()`` with its warnings: (("ok", value) or ("err", type name), [warning messages])."""
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        try:
            value = ("ok", fn())
        except Exception as e:  # noqa: BLE001 - the exception is what is compared
            value = ("err", type(e).__name__)
    return value, sorted({str(w.message) for w in caught})


# --- the Banerjee tensor, entry by entry ----------------------------------------------------------


def _surjections(r, l):
    """The number of maps from r positions onto l nodes, exactly."""
    return sum((-1) ** j * math.comb(l, j) * (l - j) ** r for j in range(l + 1))


def _banerjee_tensor(edges, n, r):
    """XGI's adjacency hypertensor: every sequence of length r that uses exactly the nodes of an edge of
    size l gets l / (number of such sequences)."""
    T = np.zeros((n,) * r)
    for e in edges:
        members = sorted(set(e))
        weight = len(members) / _surjections(r, len(members))
        for seq in product(members, repeat=r):
            if len(set(seq)) == len(members):
                T[seq] += weight
    return T


def _contract(T, a, keep):
    """T times a in every mode but the first ``keep``."""
    while T.ndim > keep:
        T = T @ a
    return T


# --- Hodge matrices -------------------------------------------------------------------------------


def _complex_simplices(rng):
    labels = rng.choice(
        [list(range(7)), [f"v{i}" for i in range(7)], [0, 1, 2, "a", "b", "c", 3.5]]
    )
    rng.shuffle(labels)
    # The constructors read the format from the first item: a list of two or three is a (members, id) or
    # (members, id, attrs) item, and a str first member of a mixed list is refused. So the first simplex
    # has four members, numbers first.
    first = sorted(rng.sample(labels, 4), key=lambda e: (isinstance(e, str), e))
    return [first] + [rng.sample(labels, rng.randint(2, 4)) for _ in range(rng.randint(0, 4))]


@pytest.mark.parametrize("seed", SEEDS)
def test_boundary_matrix_and_hodge_laplacian_equal_xgi(seed):
    rng = random.Random(seed)
    simplices = _complex_simplices(rng)
    ours, theirs = hr.SimplicialComplex(simplices), xgi_real.SimplicialComplex(simplices)
    assert list(ours.edges) == list(theirs.edges)
    ids = [e for e in theirs.edges if len(theirs.edges.members(e)) >= 2]
    choices = [None, {e: rng.randint(0, 3) for e in ids}]
    if ids:
        choices.append({e: 1 for e in ids[1:]})  # one simplex missing: KeyError
    for orientations in choices:
        for order in range(-1, 5):
            for fn in ("boundary_matrix", "hodge_laplacian"):
                (a, wa), (b, wb) = (
                    _run(lambda L=L, S=S: getattr(L, fn)(S, order, orientations, index=True))
                    for L, S in ((hr, ours), (xgi_real, theirs))
                )
                assert a[0] == b[0] and wa == wb, (fn, order, a, b)
                if a[0] == "err":
                    assert a == b
                    continue
                for x, y in zip(a[1], b[1]):
                    if isinstance(x, dict):
                        assert x == y
                    else:
                        assert x.shape == y.shape and x.dtype == y.dtype
                        assert np.array_equal(x, y), (fn, order, orientations)


def test_boundary_of_a_boundary_is_zero():
    S = hr.SimplicialComplex([[0, 1, 2, 3, 4]])
    rng = random.Random(0)
    orientations = {e: rng.randint(0, 1) for e in S.edges if len(S.edges.members(e)) >= 2}
    for k in range(1, 4):
        B1 = hr.boundary_matrix(S, k, orientations)
        B2 = hr.boundary_matrix(S, k + 1, orientations)
        assert not np.any(B1 @ B2)


@pytest.mark.parametrize("order", [2, 3])
def test_hodge_matrices_of_a_hypergraph_raise_as_xgi(order):
    edges = [[0, 1], [1, 2], [0, 2], [0, 1, 2], [0, 1, 2, 3]]
    for fn in ("boundary_matrix", "hodge_laplacian"):
        a = _run(lambda: getattr(hr, fn)(hr.Hypergraph(edges), order))
        b = _run(lambda: getattr(xgi_real, fn)(xgi_real.Hypergraph(edges), order))
        assert a == b


# --- adjacency tensor -----------------------------------------------------------------------------


@pytest.mark.parametrize("seed", SEEDS)
def test_adjacency_tensor_equals_xgi(seed):
    rng = random.Random(seed)
    n = rng.randint(1, 6)
    edges = [rng.sample(range(n), rng.randint(1, min(n, 4))) for _ in range(rng.randint(0, 5))]
    ours, theirs = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    ours.add_nodes_from(range(n))
    theirs.add_nodes_from(range(n))
    for order in range(0, 4):
        has_order = any(len(set(e)) == order + 1 for e in edges)
        for normalized in (True, False):
            A, ia = hr.adjacency_tensor(ours, order, normalized, index=True)
            B, ib = xgi_real.adjacency_tensor(theirs, order, normalized, index=True)
            assert A.shape == B.shape
            assert ia == dict(enumerate(ours.nodes))
            if has_order:
                assert A.dtype == B.dtype and ia == ib
                assert np.array_equal(A, B)
            else:
                # D75: zeros of the dtype `normalized` asks for, and the node index.
                assert not A.any() and not B.any()
                assert A.dtype == (np.float64 if normalized else np.int_)
                assert ib == {}


# --- tensor products ------------------------------------------------------------------------------


def _tensor_case(seed, uniform):
    rng = random.Random(seed)
    n = rng.randint(3, 6)
    r = rng.randint(2, min(n, 5))
    sizes = (r,) if uniform else tuple(range(1, r + 1))
    edges = [rng.sample(range(n), rng.choice(sizes)) for _ in range(rng.randint(1, 6))]
    edges.append(rng.sample(range(n), r))  # the largest edge has size r
    H = xgi_real.Hypergraph(edges)
    H.add_nodes_from(range(n))
    a = np.array([rng.choice([0.0, rng.uniform(-1, 1), rng.uniform(0, 2)]) for _ in range(n)])
    return H, edges, n, r, a


@pytest.mark.parametrize("uniform", [False, True])
@pytest.mark.parametrize("seed", SEEDS)
def test_ttsv1_is_the_tensor_product_and_equals_xgi(seed, uniform):
    H, edges, n, r, a = _tensor_case(seed, uniform)
    node_dict, edge_dict = H.nodes.memberships(), H.edges.members(dtype=dict)
    ours = hr.ttsv1(node_dict, edge_dict, r, a)
    exact = _contract(_banerjee_tensor(edges, n, r), a, 1)
    scale = max(1.0, np.abs(exact).max())
    assert np.allclose(ours, exact, rtol=1e-12, atol=1e-12 * scale)
    assert np.allclose(ours, xgi_real.ttsv1(node_dict, edge_dict, r, a), rtol=1e-12, atol=1e-12 * scale)


@pytest.mark.parametrize("uniform", [False, True])
@pytest.mark.parametrize("seed", SEEDS)
def test_ttsv2_is_the_tensor_product(seed, uniform):
    H, edges, n, r, a = _tensor_case(seed, uniform)
    edge_dict = H.edges.members(dtype=dict)
    pairs = hr.pairwise_incidence(edge_dict, r)
    assert pairs == xgi_real.pairwise_incidence(edge_dict, r)
    ours = hr.ttsv2(pairs, edge_dict, r, a, n).toarray()
    theirs = xgi_real.ttsv2(pairs, edge_dict, r, a, n).toarray()
    exact = _contract(_banerjee_tensor(edges, n, r), a, 2)
    scale = max(1.0, np.abs(exact).max())
    assert np.allclose(ours, exact, rtol=1e-12, atol=1e-12 * scale)
    off = ~np.eye(n, dtype=bool)
    assert np.allclose(ours[off], theirs[off], rtol=1e-12, atol=1e-12 * scale)
    if uniform:
        # Every diagonal entry of a uniform tensor product is 0 in both: no D70.
        assert np.allclose(np.diag(theirs), np.diag(exact), atol=1e-12 * scale)


def test_xgi_ttsv2_diagonal_departs_from_the_tensor():
    """D70: on a nonuniform hypergraph XGI's convolution branch builds each other node's series from
    a[v1], where the tensor has a[u]."""
    edges, n, r = [[0, 1], [1, 2, 3]], 4, 3
    a = np.array([0.1, 0.2, 0.3, 0.4])
    H = xgi_real.Hypergraph(edges)
    edge_dict = H.edges.members(dtype=dict)
    pairs = xgi_real.pairwise_incidence(edge_dict, r)
    exact = np.diag(_contract(_banerjee_tensor(edges, n, r), a, 2))
    ours = np.diag(hr.ttsv2(pairs, edge_dict, r, a, n).toarray())
    theirs = np.diag(xgi_real.ttsv2(pairs, edge_dict, r, a, n).toarray())
    assert np.allclose(ours, exact, rtol=1e-14)
    # T[0, 0, 1] = T[1, 1, 0] = 1/3: the diagonal is (a1/3, a0/3, 0, 0); XGI's is (a0/3, a1/3, 0, 0).
    assert np.allclose(exact, [a[1] / 3, a[0] / 3, 0, 0], rtol=1e-14)
    assert np.allclose(theirs, [a[0] / 3, a[1] / 3, 0, 0], rtol=1e-14)


def test_banerjee_coeff_is_exact():
    """D72: XGI sums the alternating series in floating point; its relative error grows from 5e-11 at
    r = 14 to 1e-4 at r = 25 and a factor of about 500 at r = 37."""
    worst_xgi = {}
    for r in range(1, 41):
        for l in range(1, r + 1):
            exact = _surjections(r, l)
            # A sum of positive terms, r steps deep: at most 2r roundings of 2**-53.
            assert abs(hr.utils.tensor.banerjee_coeff(l, r) - exact) <= 2 * r * 2**-53 * exact, (l, r)
            theirs = xgi_real.utils.tensor.banerjee_coeff(l, r)
            worst_xgi[r] = max(worst_xgi.get(r, 0.0), abs(theirs - exact) / exact)
    assert all(worst_xgi[r] <= 1e-14 for r in range(1, 13))
    assert worst_xgi[25] > 1e-5 and worst_xgi[37] > 1.0


def test_ttsv1_of_a_large_edge():
    """D72 in a tensor product: for a single edge of r nodes every weight is 1, so ttsv1 gives each node
    the product of the others' entries."""
    r = 30
    rng = np.random.default_rng(0)
    a = rng.uniform(0.5, 1.5, size=r)
    H = xgi_real.Hypergraph([list(range(r))])
    node_dict, edge_dict = H.nodes.memberships(), H.edges.members(dtype=dict)
    exact = np.array([np.prod(np.delete(a, i)) for i in range(r)])
    assert np.allclose(hr.ttsv1(node_dict, edge_dict, r, a), exact, rtol=1e-13)
    theirs = xgi_real.ttsv1(node_dict, edge_dict, r, a)
    assert np.max(np.abs(theirs / exact - 1)) > 1e-3


# --- centralities ---------------------------------------------------------------------------------


def _values(result):
    return {k: np.asarray(v, dtype=float) for k, v in result.items()}


def _assert_close(a, b, atol, rtol=0.0):
    a, b = _values(a), _values(b)
    assert list(a) == list(b)
    for k in a:
        assert a[k].shape == b[k].shape and np.allclose(a[k], b[k], atol=atol, rtol=rtol), (k, a[k], b[k])


@pytest.mark.parametrize("kind", KINDS)
@pytest.mark.parametrize("seed", SEEDS)
def test_h_and_node_edge_centralities_equal_xgi(seed, kind):
    ours, theirs, _ = _networks(kind, seed)
    for name, call in [
        ("h", lambda L, H: L.h_eigenvector_centrality(H, seed=seed)),
        ("h short", lambda L, H: L.h_eigenvector_centrality(H, max_iter=3, tol=1e-12, seed=seed)),
        ("node_edge", lambda L, H: L.node_edge_centrality(H)),
        (
            "node_edge f",
            lambda L, H: L.node_edge_centrality(
                H, f=lambda x: x, g=np.log1p, phi=np.sqrt, psi=lambda x: x**3, max_iter=50
            ),
        ),
    ]:
        (a, wa), (b, wb) = _run(lambda: call(hr, ours)), _run(lambda: call(xgi_real, theirs))
        assert a[0] == b[0] == "ok" and wa == wb, (name, a, b)
        if name.startswith("node_edge"):
            _assert_close(a[1][0], b[1][0], atol=1e-12)
            _assert_close(a[1][1], b[1][1], atol=1e-12)
        else:
            _assert_close(a[1], b[1], atol=1e-12)


@pytest.mark.parametrize("kind", ["2-uniform", "3-uniform", "4-uniform"])
@pytest.mark.parametrize("seed", SEEDS)
def test_uniform_h_eigenvector_centrality_equals_xgi(seed, kind):
    ours, theirs, _ = _networks(kind, seed)
    (a, wa), (b, wb) = (
        _run(lambda L=L, H=H: L.uniform_h_eigenvector_centrality(H, seed=seed))
        for L, H in ((hr, ours), (xgi_real, theirs))
    )
    assert a[0] == b[0] == "ok" and wa == wb
    _assert_close(a[1], b[1], atol=1e-12)


@pytest.mark.parametrize("seed", SEEDS)
def test_uniform_h_eigenvector_centrality_leaves_singletons_out(seed):
    """D76: a singleton edge on a node of the network changes nothing; XGI adds the empty product 1."""
    ours, theirs, edges = _networks("3-uniform", seed)
    before = hr.uniform_h_eigenvector_centrality(ours, max_iter=1000, seed=seed)
    node = edges[0][0]
    ours.add_edge([node])
    theirs.add_edge([node])
    assert hr.uniform_h_eigenvector_centrality(ours, max_iter=1000, seed=seed) == before
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        xgi_after = xgi_real.uniform_h_eigenvector_centrality(theirs, max_iter=1000, seed=seed)
    assert abs(xgi_after[node] - before[node]) > 1e-6


@pytest.mark.parametrize("kind", KINDS)
@pytest.mark.parametrize("seed", SEEDS)
def test_clique_eigenvector_centrality_is_the_perron_vector(seed, kind):
    """Equal to XGI where XGI's eigsh(which="LM") finds the Perron vector; on a bipartite graph it can find
    the eigenvector of -rho instead, with negative entries (D71)."""
    ours, theirs, edges = _networks(kind, seed)
    c = hr.clique_eigenvector_centrality(ours)
    x = np.array([c[n] for n in ours.nodes])
    W = hr.clique_motif_matrix(ours).toarray()
    rho = np.linalg.eigvalsh(W)[-1]
    assert np.all(x > 0) and abs(x.sum() - 1) < 1e-12
    assert np.linalg.norm(W @ x - rho * x) <= 1e-6 * rho * np.linalg.norm(x)
    bipartite = kind == "2-uniform" and _is_bipartite(edges)
    if not bipartite:
        _assert_close(c, xgi_real.clique_eigenvector_centrality(theirs), atol=1e-8)


def _z_residual(edges, n, r, x):
    """The relative Z-eigenpair residual of x for the Banerjee tensor: |T x^(r-1) - lambda x| / |T x^(r-1)|."""
    y = _contract(_banerjee_tensor(edges, n, r), x, 1)
    lam = (x @ y) / (x @ x)
    return np.linalg.norm(y - lam * x) / np.linalg.norm(y)


@pytest.mark.parametrize("kind", KINDS)
@pytest.mark.parametrize("seed", SEEDS)
def test_z_eigenvector_centrality(seed, kind):
    """Equal to XGI to its inner eigensolver's 1e-5 on a uniform hypergraph that is not a bipartite graph;
    a Z-eigenvector of the tensor whenever it converges, nonuniform hypergraphs included (D70)."""
    ours, theirs, edges = _networks(kind, seed)
    (a, wa), (b, wb) = _run(lambda: hr.z_eigenvector_centrality(ours)), _run(
        lambda: xgi_real.z_eigenvector_centrality(theirs)
    )
    assert a[0] == b[0] == "ok"
    n, r = ours.num_nodes, max(len(e) for e in edges)
    x = np.array([a[1][v] for v in range(n)])
    if not wa:
        assert _z_residual(edges, n, r, x) < 1e-5
    bipartite = kind == "2-uniform" and _is_bipartite(edges)
    if kind != "nonuniform" and not bipartite:
        _assert_close(a[1], b[1], atol=1e-5)
        if x.min() > 1e-8:
            # When the limit has zero entries (a duplicated edge can take all the weight), both stopping
            # rules compare ratios of entries at the eigensolver's noise floor, so only the values agree.
            assert wa == wb


@pytest.mark.parametrize("kind", KINDS)
@pytest.mark.parametrize("seed", SEEDS)
def test_line_vector_centrality(seed, kind):
    """Equal to XGI (networkx's power iteration, to 1e-6) when there are no duplicate edges (D77)."""
    ours, theirs, _ = _networks(kind, seed, distinct=True)
    _assert_close(hr.line_vector_centrality(ours), xgi_real.line_vector_centrality(theirs), atol=1e-5)


def test_line_vector_centrality_takes_any_ids_and_counts_every_edge():
    """D77: XGI needs the ids 0..n-1 and keys each edge by its member tuple."""
    H = hr.Hypergraph([["a", "b"], ["b", "c"], ["a", "c"]])
    c = hr.line_vector_centrality(H)
    assert set(c) == {"a", "b", "c"} and all(np.allclose(v, [1 / np.sqrt(3)]) for v in c.values())
    with pytest.raises(ValueError):
        xgi_real.line_vector_centrality(xgi_real.Hypergraph([["a", "b"], ["b", "c"], ["a", "c"]]))
    # Edge 1 doubled: the line graph has three nodes, not two.
    c = hr.line_vector_centrality(hr.Hypergraph([[0, 1], [1, 2], [1, 2]]))
    lg = np.array([[0, 1, 1], [1, 0, 1], [1, 1, 0]], dtype=float)  # every pair of edges meets
    v = np.linalg.eigh(lg)[1][:, -1]
    v = np.abs(v) / np.linalg.norm(v)
    assert np.allclose(c[1], [(v[0] + v[1] + v[2]) / 2], atol=1e-12)


def test_single_node():
    """D73: a single node scores 1; XGI raises."""
    for fn in ("h_eigenvector_centrality", "z_eigenvector_centrality", "clique_eigenvector_centrality"):
        for edges in ([[0]], [[0], [0]]):
            assert getattr(hr, fn)(hr.Hypergraph(edges)) == {0: 1.0}
            assert _run(lambda: getattr(xgi_real, fn)(xgi_real.Hypergraph(edges)))[0][0] == "err"
    H = hr.Hypergraph()
    H.add_node(0)
    assert hr.line_vector_centrality(H) == {0: []}
    G = xgi_real.Hypergraph()
    G.add_node(0)
    assert _run(lambda: xgi_real.line_vector_centrality(G))[0][0] == "err"


def test_max_iter_zero_returns_the_start():
    """D74: no iteration, the start and a warning; XGI's loop never assigns its result."""
    ours, theirs, _ = _networks("3-uniform", 0)
    (a, wa) = _run(lambda: hr.uniform_h_eigenvector_centrality(ours, max_iter=0, seed=3))
    start = np.random.default_rng(3).uniform(size=ours.num_nodes)
    assert a[0] == "ok" and wa == ["Iteration did not converge!"]
    assert np.allclose(list(a[1].values()), start / start.sum(), rtol=1e-15)
    (b, wb) = _run(lambda: hr.node_edge_centrality(ours, max_iter=0))
    assert b[0] == "ok" and wb == ["Iteration did not converge!"]
    nodes, edges = b[1]
    assert np.allclose(list(nodes.values()), 1 / ours.num_nodes)
    assert np.allclose(list(edges.values()), 1 / ours.num_edges)
    for call in (
        lambda: xgi_real.uniform_h_eigenvector_centrality(theirs, max_iter=0, seed=3),
        lambda: xgi_real.node_edge_centrality(theirs, max_iter=0),
    ):
        assert _run(call)[0] == ("err", "UnboundLocalError")


@pytest.mark.parametrize("seed", SEEDS)
def test_stats_interface_equals_the_functions(seed):
    """As in XGI, the h- and z-eigenvector stats stop after 10 iterations, the node-edge stats after 100."""
    ours, _, _ = _networks("3-uniform", seed)
    nodes, edges = hr.node_edge_centrality(ours)
    assert ours.nodes.node_edge_centrality.asdict() == nodes
    assert ours.edges.node_edge_centrality.asdict() == edges
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        assert ours.nodes.z_eigenvector_centrality.asdict() == hr.z_eigenvector_centrality(ours, 10)
        h = ours.nodes.h_eigenvector_centrality.asdict()
    assert set(h) == set(ours.nodes) and abs(sum(h.values()) - 1) < 1e-12


# --- utilities ------------------------------------------------------------------------------------


@pytest.mark.parametrize("seed", SEEDS)
def test_find_triangles_and_binomial_sequence_equal_xgi(seed):
    rng = random.Random(seed)
    n = rng.randint(3, 8)
    G = [tuple(rng.sample(range(n), 2)) for _ in range(rng.randint(2, 15))]
    import networkx as nx

    graph = nx.Graph(G)
    assert hr.find_triangles(graph) == xgi_real.find_triangles(graph)
    k, m = rng.randint(0, 5), rng.randint(0, 6)
    assert hr.binomial_sequence(k, m) == xgi_real.binomial_sequence(k, m)
