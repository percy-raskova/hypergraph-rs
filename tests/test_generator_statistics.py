"""The library's random generators against XGI 1.1, statistically (plan 2026-11-21, Tasks 16, 18, 19, 20).

The library does not reproduce XGI's draws. It must give the same distribution. Each test draws 200 hypergraphs
from the library and 200 from XGI with disjoint seeds and compares summaries with a two-sample test. The seeds
and ALPHA are fixed by the plan: a failing comparison is a finding about the algorithm, never a reason to change
them.
"""

from collections import Counter
from collections.abc import Sequence

import pytest
import scipy.stats
import xgi

import hypergraph_rs as hr
from hypergraph_rs.generators.lattice import _ring_lattice_edges

OUR_SEEDS = range(200)
XGI_SEEDS = range(1_000_000, 1_000_200)
ALPHA = 0.001


def assert_same_distribution(ours: Sequence[float], theirs: Sequence[float], label: str) -> None:
    """Two-sample Kolmogorov-Smirnov test; the message gives both means."""
    p = scipy.stats.ks_2samp(ours, theirs).pvalue
    mean_ours = sum(ours) / len(ours)
    mean_theirs = sum(theirs) / len(theirs)
    assert p >= ALPHA, f"{label}: KS p={p:.3g}; mean ours {mean_ours:.4g}, mean XGI {mean_theirs:.4g}"


def assert_same_counts(ours: Counter, theirs: Counter, label: str) -> None:
    """Chi-square test of homogeneity on a 2 x K table over the union of keys."""
    keys = sorted(set(ours) | set(theirs))
    if len(keys) < 2:
        return  # a single shared key: nothing to compare
    table = [[ours[key] for key in keys], [theirs[key] for key in keys]]
    p = scipy.stats.chi2_contingency(table).pvalue
    assert p >= ALPHA, f"{label}: chi-square p={p:.3g}; ours {sorted(ours.items())}, XGI {sorted(theirs.items())}"


def test_assert_same_counts_accepts_equal_and_rejects_different():
    assert_same_counts(Counter({1: 100, 2: 100}), Counter({1: 98, 2: 102}), "equal")
    assert_same_counts(Counter({7: 5}), Counter({7: 900}), "one shared key")
    with pytest.raises(AssertionError):
        assert_same_counts(Counter({1: 190, 2: 10}), Counter({1: 10, 2: 190}), "different")


def test_assert_same_distribution_accepts_equal_and_rejects_different():
    assert_same_distribution(list(range(200)), list(range(200)), "equal")
    with pytest.raises(AssertionError):
        assert_same_distribution(list(range(200)), [x + 100 for x in range(200)], "different")


# --- watts_strogatz_hypergraph ------------------------------------------------------------------------------


def _members(H) -> dict:
    return H.edges.members(dtype=dict)


def rewired(H, params) -> int:
    """The number of edges whose member set differs from the lattice edge with the same id."""
    n, d, k, l, _ = params
    lattice = _ring_lattice_edges(n, d, k, l)
    members = _members(H)
    return sum(1 for e, original in enumerate(lattice) if set(members[e]) != set(original))


def pooled_degrees(hypergraphs) -> Counter:
    counts: Counter = Counter()
    for H in hypergraphs:
        counts.update(H.nodes.degree.asdict().values())
    return counts


def ring_distances(hypergraphs, params) -> Counter:
    """Pool `(z - lattice[e][0]) % n` over the replaced node `z` of each rewired edge."""
    n, d, k, l, _ = params
    lattice = _ring_lattice_edges(n, d, k, l)
    counts: Counter = Counter()
    for H in hypergraphs:
        members = _members(H)
        for e, original in enumerate(lattice):
            if set(members[e]) == set(original):
                continue
            (z,) = set(members[e]) - set(original[:-1])
            counts[(z - original[0]) % n] += 1
    return counts


@pytest.mark.parametrize("params", [(20, 3, 4, 2, 0.2), (20, 3, 4, 2, 0.5), (30, 2, 4, 0, 1.0)])
def test_watts_strogatz_matches_xgi(params):
    ours = [hr.watts_strogatz_hypergraph(*params, seed=s) for s in OUR_SEEDS]
    theirs = [xgi.watts_strogatz_hypergraph(*params, seed=s) for s in XGI_SEEDS]
    assert_same_distribution([rewired(H, params) for H in ours], [rewired(H, params) for H in theirs], "rewired")
    assert_same_counts(pooled_degrees(ours), pooled_degrees(theirs), "degree")
    assert_same_counts(ring_distances(ours, params), ring_distances(theirs, params), "replacement distance")


# --- pseudofractal_simplicial_complex and apollonian_complex (deterministic: equal to XGI id for id) ---------


@pytest.mark.parametrize("name", ["pseudofractal_simplicial_complex", "apollonian_complex"])
@pytest.mark.parametrize("order", [2, 3])
@pytest.mark.parametrize("n_iter", [0, 1, 2, 3])
def test_growth_matches_xgi_exactly(name, order, n_iter):
    ours, theirs = getattr(hr, name)(order, n_iter), getattr(xgi, name)(order, n_iter)
    assert set(ours.nodes) == set(theirs.nodes)
    assert ours.edges.members(dtype=dict) == theirs.edges.members(dtype=dict)
    assert ours._edge_uid == theirs._edge_uid


# --- network_geometry_flavor ---------------------------------------------------------------------------------


def _top_simplices(S, order) -> list:
    return [m for m in S.edges.members(dtype=list) if len(m) == order + 1]


def pooled_top_degrees(complexes, order) -> Counter:
    """Pool, over every complex, the number of order-simplices each node is in."""
    counts: Counter = Counter()
    for S in complexes:
        per_node: Counter = Counter()
        for simplex in _top_simplices(S, order):
            per_node.update(simplex)
        counts.update(per_node.values())
    return counts


def max_face_count(S, order) -> int:
    """The largest number of order-simplices that share one (order-1)-face."""
    counts: Counter = Counter()
    for simplex in _top_simplices(S, order):
        for node in simplex:
            counts[simplex - {node}] += 1
    return max(counts.values())


@pytest.mark.parametrize("params", [(2, -1, 1.0, 30), (2, 0, 1.0, 30), (2, 1, 1.0, 30), (1, 0, 0.5, 30)])
def test_ngf_matches_xgi(params):
    ours = [hr.network_geometry_flavor(*params, seed=s) for s in OUR_SEEDS]
    theirs = [xgi.network_geometry_flavor(*params, seed=s) for s in XGI_SEEDS]
    assert_same_counts(pooled_top_degrees(ours, params[0]), pooled_top_degrees(theirs, params[0]), "degree")
    assert_same_distribution(
        [max_face_count(S, params[0]) for S in ours], [max_face_count(S, params[0]) for S in theirs], "max face count"
    )


def test_ngf_energy_callable_is_called_once_per_node():
    calls = []
    hr.network_geometry_flavor(2, 0, 1, 10, energy_distribution=lambda: calls.append(1) or 1.0, seed=1)
    assert len(calls) == 13


def test_ngf_different_seeds_differ():
    a = hr.network_geometry_flavor(2, 1, 1, 30, seed=42)
    b = hr.network_geometry_flavor(2, 1, 1, 30, seed=43)
    assert set(map(frozenset, a.edges.members(dtype=list))) != set(map(frozenset, b.edges.members(dtype=list)))


def test_ngf_generator_seed_is_consumed():
    import numpy as np

    rng = np.random.default_rng(5)
    a = hr.network_geometry_flavor(2, 1, 1, 30, seed=rng)
    b = hr.network_geometry_flavor(2, 1, 1, 30, seed=rng)
    assert set(map(frozenset, a.edges.members(dtype=list))) != set(map(frozenset, b.edges.members(dtype=list)))


# --- simplicial_chung_lu_hypergraph and random_nested_hypergraph ---------------------------------------------


def _edge_sets(H) -> list:
    return [frozenset(m) for m in H.edges.members(dtype=list)]


def nested_fraction(H) -> float:
    """The fraction of edges contained in another, larger edge."""
    edges = _edge_sets(H)
    if not edges:
        return 0.0
    return sum(1 for e in edges if any(e < f for f in edges)) / len(edges)


def pooled_sizes(hypergraphs) -> Counter:
    counts: Counter = Counter()
    for H in hypergraphs:
        counts.update(len(e) for e in _edge_sets(H))
    return counts


CL_K1 = {i: 1 + (7 * i) % 10 for i in range(30)}
CL_K2 = {i: sorted(CL_K1.values())[i] for i in range(30)}


@pytest.mark.parametrize("p", [0.0, 0.5, 1.0])
def test_simplicial_chung_lu_matches_xgi(p):
    ours = [hr.simplicial_chung_lu_hypergraph(CL_K1, CL_K2, p, seed=s) for s in OUR_SEEDS]
    theirs = [xgi.simplicial_chung_lu_hypergraph(CL_K1, CL_K2, p, seed=s) for s in XGI_SEEDS]
    assert_same_distribution([H.num_edges for H in ours], [H.num_edges for H in theirs], "edges")
    assert_same_distribution([nested_fraction(H) for H in ours], [nested_fraction(H) for H in theirs], "nested")
    assert_same_counts(pooled_sizes(ours), pooled_sizes(theirs), "size")
    assert_same_counts(pooled_degrees(ours), pooled_degrees(theirs), "degree")


@pytest.mark.parametrize("params", [(20, 5, 4, [0.8, 0.5]), (20, 5, 4, 0.2), (12, 6, 3, 1.0)])
def test_random_nested_matches_xgi(params):
    ours = [hr.random_nested_hypergraph(*params, seed=s) for s in OUR_SEEDS]
    theirs = [xgi.random_nested_hypergraph(*params, seed=s) for s in XGI_SEEDS]
    assert_same_distribution([H.num_edges for H in ours], [H.num_edges for H in theirs], "edges")
    assert_same_distribution([nested_fraction(H) for H in ours], [nested_fraction(H) for H in theirs], "nested")
    assert_same_counts(pooled_sizes(ours), pooled_sizes(theirs), "size")


@pytest.mark.parametrize(
    "make",
    [
        lambda seed: hr.simplicial_chung_lu_hypergraph(CL_K1, CL_K2, 0.5, seed=seed),
        lambda seed: hr.random_nested_hypergraph(20, 5, 4, [0.8, 0.5], seed=seed),
    ],
)
def test_chung_lu_and_nested_seeds(make):
    import numpy as np

    assert make(1).edges.members(dtype=dict) == make(1).edges.members(dtype=dict)
    assert make(1).edges.members(dtype=dict) != make(2).edges.members(dtype=dict)
    rng = np.random.default_rng(3)
    assert make(rng).edges.members(dtype=dict) != make(rng).edges.members(dtype=dict)


# --- uniform_configuration_model ---------------------------------------------------------------------------

CONFIG_K = {i: 1 + i % 4 for i in range(24)}  # degrees sum to 60, a multiple of 3 and not of 4


@pytest.mark.parametrize("m", [3, 4])
def test_uniform_configuration_model_matches_xgi(m):
    """XGI's algorithm (D30 retired): raise random degrees to a multiple of m, then draw m stubs at a
    time and keep them as an edge when their nodes are distinct."""
    import warnings

    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        ours = [hr.uniform_configuration_model(dict(CONFIG_K), m, seed=s) for s in OUR_SEEDS]
        theirs = [xgi.uniform_configuration_model(dict(CONFIG_K), m, seed=s) for s in XGI_SEEDS]
    assert_same_distribution([H.num_edges for H in ours], [H.num_edges for H in theirs], "edges")
    assert_same_counts(pooled_degrees(ours), pooled_degrees(theirs), "degree")
    assert all(len(e) == m for H in ours for e in _edge_sets(H))
