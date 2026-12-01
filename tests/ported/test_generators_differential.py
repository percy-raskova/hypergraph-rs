"""Differential test of the generators ported in the 2026-12-01 generators pass against the real XGI 1.1 (the
test-only oracle), and of the skip samplers against the models they sample.

The uniform stochastic block and planted partition models, the flag complexes and ``shuffle_hyperedges`` run
XGI's code over the library's classes and draw from numpy's stream, so the same seed must give XGI's network,
id for id. ``node_swap`` must give XGI's members for every edge. Registered divergences are checked as the
register states them: D78 (a block of probability 1), D79 (``node_swap`` in place), D80 (the skip of
Chung-Lu and the degree-corrected SBM), D81 (the skip sampler's tiny probabilities and exact candidate
counts), D82 (``shuffle_hyperedges`` redraws a repeated edge and keeps id types) and D83 (Chung-Lu's
degenerate sequences).

D80 changes the draws, so the degree-corrected SBM is compared with XGI's code with the one-line correction
applied (its ``geometric`` shifted by one), id for id, and both libraries' Chung-Lu and SBM incidences are
compared with the model's probabilities. Each statistical check is a fixed-seed z-test at 5 standard
deviations; XGI's uncorrected sampler misses the same targets by more than 10.
"""

import importlib
import itertools
import math
import random
import warnings
from collections import Counter

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
nx = pytest.importorskip("networkx")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(12)


def _members(H) -> dict:
    return {e: set(m) for e, m in H.edges.members(dtype=dict).items()}


def _same_network(ours, theirs) -> None:
    assert list(ours.nodes) == list(theirs.nodes)
    assert list(ours.edges) == list(theirs.edges)
    assert _members(ours) == _members(theirs)


# --- uniform stochastic block model and planted partition (D78) --------------------------------------------


def _block_tensor(rng, blocks, m, scale):
    return rng.random([blocks] * m) * scale


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("m", [2, 3, 4])
def test_uniform_sbm_matches_xgi_draw_for_draw(seed, m):
    rng = np.random.default_rng(1000 + seed)
    blocks = 1 + seed % 3
    sizes = list(rng.integers(1, 9, size=blocks))
    n = int(sum(sizes))
    p = _block_tensor(rng, blocks, m, scale=[0.9, 0.2, 0.01][m - 2])
    ours = hr.uniform_stochastic_block_model(n, m, p, sizes, seed=seed)
    theirs = xgi_real.uniform_stochastic_block_model(n, m, p, sizes, seed=seed)
    _same_network(ours, theirs)
    assert all(len(e) == m for e in ours.edges.members(dtype=list))


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize(("n", "m", "k", "epsilon", "rho"), [(40, 2, 6, 0.5, 0.5), (30, 3, 4, 0.9, 0.3), (24, 4, 3, 0.1, 0.7)])
def test_planted_partition_matches_xgi_draw_for_draw(seed, n, m, k, epsilon, rho):
    ours = hr.uniform_planted_partition_model(n, m, k, epsilon, rho, seed=seed)
    theirs = xgi_real.uniform_planted_partition_model(n, m, k, epsilon, rho, seed=seed)
    _same_network(ours, theirs)


def test_sbm_errors_are_xgis():
    p = np.full((2, 2), 0.5)
    for args in [(4, 2, p, [1, 2, 1]), (4, 3, p, [2, 2]), (4, 2, np.full((2, 3), 0.5), [2, 2]), (4, 2, p * 3, [2, 2]), (5, 2, p, [2, 2])]:
        with pytest.raises(ValueError) as ours:
            hr.uniform_stochastic_block_model(*args)
        with pytest.raises(ValueError) as theirs:
            xgi_real.uniform_stochastic_block_model(*args)
        assert str(ours.value) == str(theirs.value)
    for args in [(10, 2, 3, 0.5, 1.5), (10, 2, -1, 0.5, 0.5), (10, 2, 3, 1.5, 0.5)]:
        with pytest.raises(ValueError) as ours:
            hr.uniform_planted_partition_model(*args)
        with pytest.raises(ValueError) as theirs:
            xgi_real.uniform_planted_partition_model(*args)
        assert str(ours.value) == str(theirs.value)


def test_d78_a_block_of_probability_one_takes_every_tuple_of_distinct_nodes():
    sizes, m = [3, 2], 2
    p = np.array([[1.0, 0.0], [0.0, 1.0]])
    partition = [[0, 1, 2], [3, 4]]
    with pytest.raises(TypeError):  # XGI builds tuples of whole partitions
        xgi_real.uniform_stochastic_block_model(5, m, p, sizes, seed=1)
    expected = []
    for block in itertools.product(range(2), repeat=m):
        if p[block] == 1:
            expected += [set(e) for e in itertools.product(*(partition[i] for i in block)) if len(set(e)) == m]
    ours = hr.uniform_stochastic_block_model(5, m, p, sizes, seed=1)
    assert list(ours.edges.members(dtype=list)) == expected  # 6 ordered pairs in block 0, 2 in block 1
    # The general branch with every trial a success gives the same: p = 1 - 2^-53 draws all of them too
    # with overwhelming probability.
    almost = hr.uniform_stochastic_block_model(5, m, p * (1 - 2**-53), sizes, seed=1)
    assert list(almost.edges.members(dtype=list)) == expected


def test_sbm_edge_frequencies_match_the_model():
    """Each ordered tuple of distinct nodes in block b is drawn with probability p[b]."""
    sizes, m = [4, 3], 2
    p = np.array([[0.3, 0.05], [0.05, 0.6]])
    runs = 1500
    counts = Counter()
    for seed in range(runs):
        for e in hr.uniform_stochastic_block_model(7, m, p, sizes, seed=seed).edges.members(dtype=list):
            counts[frozenset(e)] += 1
    group = [0] * 4 + [1] * 3
    worst = 0.0
    for u, v in itertools.combinations(range(7), 2):
        q = p[group[u], group[v]]
        # the pair is two ordered tuples, (u, v) and (v, u), each drawn with probability q
        mean, var = 2 * q * runs, 2 * q * (1 - q) * runs
        worst = max(worst, abs(counts[frozenset((u, v))] - mean) / math.sqrt(var))
    assert worst < 5, worst


# --- degree-corrected SBM and Chung-Lu (D80, D83) ------------------------------------------------------------


@pytest.fixture
def xgi_corrected_skip(monkeypatch):
    """XGI's generators.random with its geometric shifted by one: XGI's code with D80's correction."""
    module = importlib.import_module("xgi.generators.random")
    original = module.geometric
    monkeypatch.setattr(module, "geometric", lambda p, rng=None: original(p, rng=rng) - 1)
    return module


def _dcsbm_inputs(seed, n=30, groups=2):
    rnd = random.Random(seed)
    k1 = {i: rnd.randint(1, 8) for i in range(n)}
    k2 = {i: sorted(k1.values())[i] for i in range(n)}
    g1 = {i: rnd.randrange(groups) for i in range(n)}
    g2 = {i: rnd.randrange(groups) for i in range(n)}
    total = sum(k1.values())
    omega = np.full((groups, groups), total // (4 * groups * groups))
    omega[np.diag_indices(groups)] += (total - omega.sum()) // groups
    return k1, k2, g1, g2, omega


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("groups", [1, 2, 3])
def test_dcsbm_matches_xgi_with_the_corrected_skip(seed, groups, xgi_corrected_skip):
    k1, k2, g1, g2, omega = _dcsbm_inputs(seed, groups=groups)
    with warnings.catch_warnings(record=True) as ours_w:
        warnings.simplefilter("always")
        ours = hr.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega, seed=seed)
    with warnings.catch_warnings(record=True) as theirs_w:
        warnings.simplefilter("always")
        theirs = xgi_corrected_skip.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega, seed=seed)
    _same_network(ours, theirs)
    assert [str(w.message) for w in ours_w] == [str(w.message) for w in theirs_w]


def test_dcsbm_warns_as_xgi_warns():
    k1, k2, g1, g2, omega = _dcsbm_inputs(3)
    k2 = {e: s + 1 for e, s in k2.items()}
    for lib in (hr, xgi_real):
        with pytest.warns(UserWarning) as record:
            lib.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega * 3, seed=1)
        assert [str(w.message) for w in record] == [
            "The sum of the degree sequence does not match the sum of the size sequence",
            "The sum of the degree sequence does not match the entries in the omega matrix",
        ]


def _incidence_z(pairs: dict, counts: Counter, runs: int) -> tuple[float, float]:
    """(z of the total incidence count, worst z over the pairs) against Bernoulli(prob) pairs."""
    total = sum(counts.values())
    mean = runs * sum(pairs.values())
    var = runs * sum(q * (1 - q) for q in pairs.values())
    worst = max(
        abs(counts[pair] - runs * q) / math.sqrt(runs * q * (1 - q))
        for pair, q in pairs.items()
        if 0 < q < 1
    )
    return (total - mean) / math.sqrt(var), worst


def _dcsbm_probabilities(k1, k2, g1, g2, omega):
    kappa1, kappa2 = Counter(), Counter()
    for u, g in g1.items():
        kappa1[g] += k1[u]
    for v, g in g2.items():
        kappa2[g] += k2[v]
    return {
        (u, v): min(k1[u] * k2[v] * omega[g1[u], g2[v]] / (kappa1[g1[u]] * kappa2[g2[v]]), 1)
        for u in k1
        for v in k2
    }


def _incidences(make, runs) -> Counter:
    counts = Counter()
    for seed in range(runs):
        H = make(seed)
        for e, members in H.edges.members(dtype=dict).items():
            for u in members:
                counts[(u, e)] += 1
    return counts


def test_d80_dcsbm_draws_each_pair_with_the_model_probability():
    k1 = {i: [6, 5, 4, 3, 3, 2, 2, 1][i] for i in range(8)}
    k2 = {i: [7, 6, 5, 4, 2, 2][i] for i in range(6)}
    g1 = {i: i % 2 for i in range(8)}
    g2 = {i: i // 3 for i in range(6)}
    omega = np.array([[10, 4], [3, 9]])
    pairs = _dcsbm_probabilities(k1, k2, g1, g2, omega)
    runs = 3000
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        ours = _incidences(lambda s: hr.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega, seed=s), runs)
        theirs = _incidences(lambda s: xgi_real.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, omega, seed=s), runs)
    z_total, z_worst = _incidence_z(pairs, ours, runs)
    assert abs(z_total) < 5 and z_worst < 5, (z_total, z_worst)
    z_total, _ = _incidence_z(pairs, theirs, runs)
    assert z_total < -10, z_total  # XGI's skip draws too few
    # XGI never draws a group's first (largest) edge for a node whose probability for it is below 1.
    firsts = [0, 3]  # the largest edge of each edge group
    missed = [(u, v) for u in k1 for v in firsts if 0 < pairs[(u, v)] < 1]
    assert len(missed) > 5
    assert all(theirs[pair] == 0 and ours[pair] > 0 for pair in missed)


def test_dcsbm_a_group_with_zero_total_joins_nothing():
    k1, k2 = {0: 0, 1: 0, 2: 3}, {0: 2, 1: 1}
    g1, g2 = {0: 0, 1: 0, 2: 1}, {0: 0, 1: 0}
    with warnings.catch_warnings():
        warnings.simplefilter("error", RuntimeWarning)  # XGI divides 0 by 0 here
        warnings.simplefilter("ignore", UserWarning)
        H = hr.degree_corrected_stochastic_block_model_hypergraph(k1, k2, g1, g2, np.array([[0], [3]]), seed=1)
    assert all(not ({0, 1} & set(m)) for m in H.edges.members(dtype=list))


CL_CASES = [
    ({i: 5 for i in range(20)}, {i: 5 for i in range(20)}),
    ({i: 1 + (7 * i) % 10 for i in range(30)}, {i: sorted(1 + (7 * j) % 10 for j in range(30))[i] for i in range(30)}),
    ({i: [30, 12, 6, 3, 2, 1, 1, 1][i] for i in range(8)}, {i: [20, 10, 8, 5, 5, 4, 2][i] for i in range(7)}),
]


@pytest.mark.parametrize(("k1", "k2"), CL_CASES)
def test_d80_chung_lu_draws_each_pair_with_the_model_probability(k1, k2):
    total = sum(k1.values())
    pairs = {(u, v): min(k1[u] * k2[v] / total, 1) for u in k1 for v in k2}
    runs = 600
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        ours = _incidences(lambda s: hr.chung_lu_hypergraph(k1, k2, seed=s), runs)
        theirs = _incidences(lambda s: xgi_real.chung_lu_hypergraph(k1, k2, seed=s), runs)
    z_total, z_worst = _incidence_z(pairs, ours, runs)
    assert abs(z_total) < 5 and z_worst < 5.5, (z_total, z_worst)
    z_total, _ = _incidence_z(pairs, theirs, runs)
    assert z_total < -10, z_total


@pytest.mark.filterwarnings("ignore:The sum of the degree sequence")
def test_d83_chung_lu_degenerate_sequences():
    zeros, ones = {0: 0, 1: 0}, {0: 1, 1: 1}
    H = hr.chung_lu_hypergraph(zeros, ones, seed=1)
    assert (list(H.nodes), H.num_edges) == ([0, 1], 0)
    with pytest.raises(ZeroDivisionError):
        xgi_real.chung_lu_hypergraph(zeros, ones, seed=1)
    H = hr.chung_lu_hypergraph(ones, {}, seed=1)
    assert (list(H.nodes), H.num_edges) == ([0, 1], 0)
    with pytest.raises(IndexError):
        xgi_real.chung_lu_hypergraph(ones, {}, seed=1)
    for bad in (-1, float("nan"), float("inf")):
        with pytest.raises(ValueError, match="finite and nonnegative"):
            hr.chung_lu_hypergraph({0: bad, 1: 2, 2: 1}, ones, seed=1)
        with pytest.raises(ValueError, match="finite and nonnegative"):
            hr.chung_lu_hypergraph(ones, {0: bad, 1: 2}, seed=1)
    with pytest.raises(IndexError):
        xgi_real.chung_lu_hypergraph({0: -1, 1: 2, 2: 1}, ones, seed=1)
    assert xgi_real.chung_lu_hypergraph({0: float("nan"), 1: 2}, ones, seed=1).num_edges == 0


# --- the skip sampler (D81) ------------------------------------------------------------------------------------


def test_d81_tiny_probabilities_are_long_skips():
    n, m, k = 1500, 8, 10
    expected = n * k / m  # 1875 edges; the wiring probability is 3.0e-18, below 2^-53
    H = hr.uniform_erdos_renyi_model(n, m, k, p_type="degree", seed=1)
    assert abs(H.num_edges - expected) < 5 * math.sqrt(expected), H.num_edges
    assert xgi_real.uniform_erdos_renyi_model(n, m, k, p_type="degree", seed=1).num_edges == 0
    # C(1500, 8) = 6.2e20 > 2^64: the whole index space is sampled, so the smallest member of an edge
    # has the uniform model's mean (n + 1) / (m + 1) - 1 = 165.8, with a standard error near 3.5.
    smallest = [min(e) for e in H.edges.members(dtype=list)]
    assert abs(sum(smallest) / len(smallest) - 165.8) < 20
    q = k * n / (m * math.comb(n, m))
    H = hr.fast_random_hypergraph(n, [0] * (m - 2) + [q], seed=2)
    assert abs(H.num_edges - expected) < 5 * math.sqrt(expected), H.num_edges
    assert xgi_real.fast_random_hypergraph(n, [0] * (m - 2) + [q], seed=2).num_edges == 0
    # 4060 candidates at p = 1e-17: 4e-14 edges expected. The sampler took every candidate.
    assert hr.fast_random_hypergraph(30, [0, 1e-17], seed=1).num_edges == 0


def test_d81_a_candidate_count_above_2_to_the_128_is_refused():
    with pytest.raises(ValueError, match="more than 2\\^128"):
        hr.uniform_erdos_renyi_model(10**6, 10, 1.0, p_type="degree", seed=1)
    with pytest.raises(ValueError, match="more than 2\\^128"):
        hr.fast_random_hypergraph(10**6, [0] * 8 + [1e-50], seed=1)
    # Below the limit, multiedges index n^m tuples exactly: 1500^8 = 2.6e25.
    H = hr.uniform_erdos_renyi_model(1500, 8, 10, p_type="degree", multiedges=True, seed=3)
    distinct = math.prod(1 - i / 1500 for i in range(8))  # tuples with a repeated node are dropped
    assert abs(H.num_edges - 1875 * distinct) < 5 * math.sqrt(1875), H.num_edges


# --- node_swap (D79) ---------------------------------------------------------------------------------------------


def _random_edges(rnd, n, sizes, count):
    return [rnd.sample(range(n), rnd.choice(sizes)) for _ in range(count)]


@pytest.mark.parametrize("seed", SEEDS)
def test_node_swap_matches_xgis_members(seed):
    rnd = random.Random(seed)
    edges = _random_edges(rnd, 9, (1, 2, 3, 4), 14)
    ours_h, theirs_h = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    nodes = [n for n in ours_h.nodes if ours_h.degree(n) > 0]
    for order in [None, 1, 2, 3]:
        for a, b in itertools.combinations(nodes[:5], 2):
            try:
                theirs = xgi_real.node_swap(theirs_h, a, b, order=order)
            except ValueError as e:
                with pytest.raises(ValueError, match=str(e)):
                    hr.node_swap(ours_h, a, b, order=order)
                continue
            ours = hr.node_swap(ours_h, a, b, order=order)
            assert _members(ours) == _members(theirs)
            assert list(ours.edges) == list(ours_h.edges)  # D79: in place
            assert list(ours.nodes) == list(ours_h.nodes)


def test_d79_order_zero_attributes_and_positions():
    edges = [[1], [2], [1, 3], [2, 4], [2, 3, 4]]
    H, X = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    # order 0 swaps the singletons only; XGI swaps in every edge
    assert _members(hr.node_swap(H, 1, 2, order=0)) == {0: {2}, 1: {1}, 2: {1, 3}, 3: {2, 4}, 4: {2, 3, 4}}
    assert _members(xgi_real.node_swap(X, 1, 2, order=0)) == {0: {2}, 1: {1}, 2: {2, 3}, 3: {1, 4}, 4: {1, 3, 4}}
    # an edge keeps its id, position and attributes; XGI re-adds it at the end without them
    H.set_edge_attributes({2: {"w": 5}})
    X.set_edge_attributes({2: {"w": 5}})
    ours, theirs = hr.node_swap(H, 1, 2, order=1), xgi_real.node_swap(X, 1, 2, order=1)
    assert _members(ours) == _members(theirs) == {0: {1}, 1: {2}, 2: {2, 3}, 3: {1, 4}, 4: {2, 3, 4}}
    assert list(ours.edges) == [0, 1, 2, 3, 4] and ours.edges[2] == {"w": 5}
    assert list(theirs.edges) == [0, 1, 4, 2, 3] and theirs.edges[2] == {}


# --- shuffle_hyperedges (D82) -----------------------------------------------------------------------------------


def _has_repeated_edge(H) -> bool:
    counts = Counter(frozenset(m) for m in H.edges.members(dtype=list))
    return any(c > 1 for c in counts.values())


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("ids", ["int", "str"])
def test_shuffle_matches_xgi_when_xgi_repeats_no_edge(seed, ids):
    rnd = random.Random(seed)
    edges = _random_edges(rnd, 400, (2, 3, 4), 30)
    if ids == "str":
        edges = [[f"n{u}" for u in e] for e in edges]
    order = 1 + seed % 3
    ours = hr.shuffle_hyperedges(hr.Hypergraph(edges), order=order, p=0.7, seed=seed)
    theirs = xgi_real.shuffle_hyperedges(xgi_real.Hypergraph(edges), order=order, p=0.7, seed=seed)
    assert not _has_repeated_edge(theirs)  # sparse: XGI's draws repeat nothing
    _same_network(ours, theirs)


def test_d82_a_repeated_edge_is_drawn_again():
    edges = [[0, 1], [1, 2], [2, 3], [3, 4], [0, 4], [0, 2]]
    xgi_repeats = 0
    for seed in range(100):
        ours = hr.shuffle_hyperedges(hr.Hypergraph(edges), order=1, p=1, seed=seed)
        assert not _has_repeated_edge(ours)
        assert ours.num_edges == 6
        xgi_repeats += _has_repeated_edge(xgi_real.shuffle_hyperedges(xgi_real.Hypergraph(edges), order=1, p=1, seed=seed))
    assert xgi_repeats > 50  # 6 of the 10 pairs on 5 nodes: XGI repeats one in most draws


def test_d82_ids_keep_their_type():
    edges = [[0, "a"], [1, "b"], ["a", "b"]]
    ours = hr.shuffle_hyperedges(hr.Hypergraph(edges), order=1, p=1, seed=3)
    assert list(ours.nodes) == [0, "a", 1, "b"]
    assert {type(u) for e in ours.edges.members(dtype=list) for u in e} <= {int, str}
    theirs = xgi_real.shuffle_hyperedges(xgi_real.Hypergraph(edges), order=1, p=1, seed=3)
    assert len(theirs.nodes) > 4  # numpy turned 0 and 1 into the new nodes '0' and '1'


# --- flag complexes ------------------------------------------------------------------------------------------------


def _graph(seed, n=14, p=0.4):
    G = nx.gnp_random_graph(n, p, seed=seed)
    if seed % 2:
        G = nx.relabel_nodes(G, {u: f"v{u}" for u in G})
    return G


@pytest.mark.parametrize("seed", SEEDS)
def test_flag_complexes_match_xgi(seed):
    G = _graph(seed)
    for max_order in [1, 2, 3, 4]:
        _same_network(hr.flag_complex(G, max_order), xgi_real.flag_complex(G, max_order))
    ps = [0.5, 0.3, 0.8]
    _same_network(hr.flag_complex(G, 4, ps, seed=seed), xgi_real.flag_complex(G, 4, ps, seed=seed))
    _same_network(hr.flag_complex_d2(G), xgi_real.flag_complex_d2(G))
    _same_network(hr.flag_complex_d2(G, 0.4, seed=seed), xgi_real.flag_complex_d2(G, 0.4, seed=seed))
    _same_network(hr.random_flag_complex(12, 0.5, 3, seed=seed), xgi_real.random_flag_complex(12, 0.5, 3, seed=seed))
    _same_network(hr.random_flag_complex_d2(12, 0.5, seed=seed), xgi_real.random_flag_complex_d2(12, 0.5, seed=seed))
    assert isinstance(hr.flag_complex(G), hr.SimplicialComplex)


def test_flag_complex_errors_are_xgis():
    for args in [(10, 1.5), (10, -0.1)]:
        for fn in ("random_flag_complex", "random_flag_complex_d2"):
            with pytest.raises(ValueError) as ours:
                getattr(hr, fn)(*args)
            with pytest.raises(ValueError) as theirs:
                getattr(xgi_real, fn)(*args)
            assert str(ours.value) == str(theirs.value)
