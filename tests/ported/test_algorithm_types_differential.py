"""Differential test of the result types of the algorithms against the real XGI 1.1 (the test-only oracle).

XGI returns numpy scalars from the Katz centrality and the dynamical assortativity, ``int`` distances (and
``numpy.inf`` for a node not reached) from the shortest paths, generators from ``shortest_path_length`` and
``connected_components``, and an ``itertools.chain`` from ``powerset``. These are XGI's here too: the same
types, the same values (bit for bit, except the Katz centrality's series, which runs in the Rust core), the
same laziness and the same draws from a seed.
"""

import itertools
import types
import warnings

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402
from hypergraph_rs.algorithms.assortativity import _choose_degrees  # noqa: E402

EDGES = {
    "chain": [[1, 2, 3], [3, 4], [4, 5, 6], [6, 1], [7, 8, 1]],
    "components": [[1, 2, 3], [3, 4], [5, 6], [8], [9, 10, 11]],
    "strings": [["a", "b", "c"], ["c", "d"], ["e", "f", "a"], ["x", "y"]],
    "uniform": [[1, 2, 3], [3, 4, 5], [5, 6, 1], [2, 4, 6], [1, 4, 7]],
    "mixed": [[1, 2, 3], [3, 4, 5, 6], [5, 6], [2, 7], [1, 8, 9, 2]],
}


def _pair(key, isolated=False):
    out = []
    for lib in (hr, xgi_real):
        H = lib.Hypergraph(EDGES[key])
        if isolated:
            H.add_node(99)
        out.append(H)
    return out


def _same_dict(ours, theirs):
    assert list(ours.items()) == list(theirs.items())
    assert [type(v) for v in ours.values()] == [type(v) for v in theirs.values()]


@pytest.mark.parametrize("key", list(EDGES))
@pytest.mark.parametrize("isolated", [False, True])
def test_katz_centrality_is_numpy_float64(key, isolated):
    ours_H, theirs_H = _pair(key, isolated)
    for ours, theirs in (
        (hr.katz_centrality(ours_H), xgi_real.katz_centrality(theirs_H)),
        (ours_H.nodes.katz_centrality.asdict(), theirs_H.nodes.katz_centrality.asdict()),
    ):
        assert list(ours) == list(theirs)
        assert {type(v) for v in ours.values()} == {type(v) for v in theirs.values()} == {np.float64}
        assert np.allclose(list(ours.values()), list(theirs.values()), rtol=1e-12, atol=0)


def test_katz_centrality_without_edges():
    ours_H, theirs_H = hr.Hypergraph(), xgi_real.Hypergraph()
    ours_H.add_nodes_from([1, 2])
    theirs_H.add_nodes_from([1, 2])
    _same_dict(hr.katz_centrality(ours_H), xgi_real.katz_centrality(theirs_H))


@pytest.mark.parametrize("key", list(EDGES))
def test_dynamical_assortativity_is_xgis(key):
    ours_H, theirs_H = _pair(key)
    try:
        theirs = xgi_real.dynamical_assortativity(theirs_H)
    except Exception as e:  # noqa: BLE001
        with pytest.raises(Exception) as info:
            hr.dynamical_assortativity(ours_H)
        assert (type(info.value).__name__, str(info.value)) == (type(e).__name__, str(e))
        return
    ours = hr.dynamical_assortativity(ours_H)
    assert type(ours) is type(theirs) is np.float64
    assert ours == theirs


@pytest.mark.parametrize("key", list(EDGES))
@pytest.mark.parametrize("kind", ["uniform", "top-2", "top-bottom"])
@pytest.mark.parametrize("exact", [True, False])
@pytest.mark.parametrize("seed", [3, 17, "generator"])
def test_degree_assortativity_is_xgis(key, kind, exact, seed):
    ours_H, theirs_H = _pair(key)
    s_ours, s_theirs = (
        (np.random.default_rng(8), np.random.default_rng(8)) if seed == "generator" else (seed, seed)
    )
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", RuntimeWarning)  # numpy's for a correlation of constants
        ours = hr.degree_assortativity(ours_H, kind=kind, exact=exact, num_samples=200, seed=s_ours)
        theirs = xgi_real.degree_assortativity(theirs_H, kind=kind, exact=exact, num_samples=200, seed=s_theirs)
    assert type(ours) is type(theirs)
    assert ours == theirs
    if seed == "generator":
        assert s_ours.bit_generator.state == s_theirs.bit_generator.state


@pytest.mark.parametrize(
    "args",
    [({1, 2, 3}, "uniform"), ({1, 2, 3}, "top-2"), ({4, 1, 2, 3}, "top-bottom"), ({1}, "uniform"), ({1, 2}, "bad")],
)
def test_choose_degrees_is_xgis(args):
    from xgi.algorithms.assortativity import _choose_degrees as theirs_choose

    e, kind = args
    k = {1: 3, 2: 1, 3: 2, 4: 5}

    def run(f):
        try:
            return f(e, k, kind, rng=np.random.default_rng(4))
        except Exception as exc:  # noqa: BLE001
            return type(exc).__name__, str(exc)

    assert run(_choose_degrees) == run(theirs_choose)


@pytest.mark.parametrize("key", list(EDGES))
def test_single_source_shortest_path_length_is_xgis(key):
    ours_H, theirs_H = _pair(key, isolated=True)
    for source in list(theirs_H.nodes):
        _same_dict(
            hr.single_source_shortest_path_length(ours_H, source),
            xgi_real.single_source_shortest_path_length(theirs_H, source),
        )


@pytest.mark.parametrize("key", list(EDGES))
def test_shortest_path_length_is_xgis_generator(key):
    ours_H, theirs_H = _pair(key, isolated=True)
    ours, theirs = hr.shortest_path_length(ours_H), xgi_real.shortest_path_length(theirs_H)
    assert isinstance(ours, types.GeneratorType) and isinstance(theirs, types.GeneratorType)
    ours, theirs = list(ours), list(theirs)
    assert [s for s, _ in ours] == [s for s, _ in theirs]
    for (_, a), (_, b) in zip(ours, theirs):
        _same_dict(a, b)


@pytest.mark.parametrize("key", list(EDGES))
def test_connected_components_is_xgis_generator(key):
    ours_H, theirs_H = _pair(key, isolated=True)
    ours, theirs = hr.connected_components(ours_H), xgi_real.connected_components(theirs_H)
    assert isinstance(ours, types.GeneratorType) and isinstance(theirs, types.GeneratorType)
    assert list(ours) == list(theirs)


def test_connected_components_of_the_empty_network():
    assert list(hr.connected_components(hr.Hypergraph())) == list(xgi_real.connected_components(xgi_real.Hypergraph()))


POWERSET_ARGS = [
    {},
    {"include_empty": True},
    {"include_full": True},
    {"include_singletons": False},
    {"include_empty": True, "include_singletons": False, "include_full": True},
    {"max_size": 2},
    {"max_size": 10},
    {"max_size": 0},
    {"max_size": -1},
    {"include_empty": True, "max_size": -1},
]


@pytest.mark.parametrize("items", [[1, 2, 3, 4], ["b", "a"], [], [(1, 2), 3, "x"]])
@pytest.mark.parametrize("kwargs", POWERSET_ARGS)
def test_powerset_is_xgis_chain(items, kwargs):
    ours, theirs = hr.powerset(items, **kwargs), xgi_real.powerset(items, **kwargs)
    assert type(ours) is type(theirs) is itertools.chain
    assert list(ours) == list(theirs)
    assert list(ours) == list(theirs) == []  # single use, as in XGI


def test_powerset_takes_any_iterable_once():
    ours = list(hr.powerset(iter([3, 1, 2]), include_full=True))
    assert ours == list(xgi_real.powerset(iter([3, 1, 2]), include_full=True))
