"""Differential test of view and stat caching against the real XGI 1.1 (the test-only oracle).

A network keeps one view of its nodes and one of its edges (XGI's `_nodeview` and `_edgeview`), and a view keeps
each stat it has made in its `__dict__` (XGI's `IDView.__getattr__` and `_stat_property`). So `H.nodes is
H.nodes` and `H.nodes.degree is H.nodes.degree`. A stat is lazy in both libraries, so a kept stat still reads
the network as it is when it is evaluated. Every case runs on both libraries and compares the results.
"""

import gc
import pickle
import weakref

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

LIBS = (hr, xgi_real)
CLASSES = ("Hypergraph", "DiHypergraph", "SimplicialComplex")


def _network(lib, cls):
    N = getattr(lib, cls)()
    if cls == "DiHypergraph":
        N.add_edge(([1], [2, 3]))
    elif cls == "SimplicialComplex":
        N.add_simplex([1, 2, 3])
    else:
        N.add_edge([1, 2, 3])
    return N


def _grow(N, cls):
    if cls == "DiHypergraph":
        N.add_edge(([1], [4]))
    elif cls == "SimplicialComplex":
        N.add_simplex([1, 4])
    else:
        N.add_edge([1, 4])


def _degree(cls):
    return "in_degree" if cls == "DiHypergraph" else "degree"


def _both(build):
    return [build(lib) for lib in LIBS]


@pytest.mark.parametrize("cls", CLASSES)
def test_a_network_keeps_its_views_and_a_view_its_stats(cls):
    def build(lib):
        N = _network(lib, cls)
        deg = _degree(cls)
        some = N.nodes.filterby(deg, 1)
        return {
            "nodes": N.nodes is N.nodes,
            "edges": N.edges is N.edges,
            "node stat": getattr(N.nodes, deg) is getattr(N.nodes, deg),
            "edge stat": N.edges.order is N.edges.order,
            "attrs": N.nodes.attrs is N.nodes.attrs,
            "in __dict__": deg in N.nodes.__dict__,
            "filtered view is new": N.nodes.filterby(deg, 1) is not N.nodes.filterby(deg, 1),
            "filtered view keeps its stats": getattr(some, deg) is getattr(some, deg),
            "called stat is new": N.edges.order(degree=1) is not N.edges.order(degree=1),
        }

    ours, theirs = _both(build)
    assert ours == theirs
    assert all(ours.values())


@pytest.mark.parametrize("cls", CLASSES)
def test_a_kept_stat_reads_the_network_as_it_is(cls):
    def build(lib):
        N = _network(lib, cls)
        stat = getattr(N.nodes, _degree(cls))
        before = stat.asdict()
        _grow(N, cls)
        return [before, stat.asdict(), stat is getattr(N.nodes, _degree(cls))]

    ours, theirs = _both(build)
    assert ours == theirs
    assert ours[0] != ours[1] and ours[2]


@pytest.mark.parametrize("cls", CLASSES)
def test_a_copy_has_its_own_views(cls):
    def build(lib):
        N = _network(lib, cls)
        views = (N.nodes, N.edges)
        out = []
        for M in (N.copy(), pickle.loads(pickle.dumps(N))):
            out.append(
                [M.nodes is not views[0], M.edges is not views[1], M.nodes is M.nodes, list(M.nodes)]
            )
        return out

    ours, theirs = _both(build)
    assert ours == theirs


def test_a_registered_stat_is_kept():
    def build(lib):
        @lib.nodestat_func
        def cached_probe(net, bunch):
            return {n: 1 for n in bunch}

        H = lib.Hypergraph([[1, 2]])
        first = H.nodes.cached_probe
        return [first is H.nodes.cached_probe, "cached_probe" in H.nodes.__dict__, first.asdict()]

    ours, theirs = _both(build)
    assert ours == theirs == [True, True, {1: 1, 2: 1}]


def test_an_unknown_stat_is_not_kept():
    def build(lib):
        H = lib.Hypergraph([[1, 2]])
        with pytest.raises(AttributeError):
            H.nodes.no_such_stat  # noqa: B018 - the lookup is the test
        return "no_such_stat" in H.nodes.__dict__

    assert _both(build) == [False, False]


@pytest.mark.parametrize("cls", CLASSES)
def test_a_network_whose_view_keeps_a_stat_is_collected(cls):
    """The network holds its view, the view its stat, and the stat the network: a cycle the collector
    frees."""

    def build(lib):
        N = _network(lib, cls)
        getattr(N.nodes, _degree(cls))
        N.edges.order
        alive = weakref.ref(N)
        del N
        gc.collect()
        return alive() is None

    assert _both(build) == [True, True]


@pytest.mark.parametrize("cls", CLASSES)
def test_networks_and_views_take_weak_references(cls):
    def build(lib):
        N = _network(lib, cls)
        refs = [weakref.ref(N), weakref.ref(N.nodes), weakref.ref(N.edges)]
        before = [r() is not None for r in refs]
        del N
        gc.collect()
        return before, [r() is None for r in refs]

    assert _both(build) == [([True] * 3, [True] * 3)] * 2
