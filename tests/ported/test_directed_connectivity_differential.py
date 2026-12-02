"""Differential test of iteration, connectivity and ``subhypergraph`` on a DiHypergraph against the
real XGI 1.1 (the oracle), and of the connected functions on networks without nodes.

- ``iter(D)`` gives the node ids in the order added, as XGI's ``DiHypergraph.__iter__``.
- ``reversed(view)`` raises ``TypeError`` (``Mapping.__reversed__`` is None), as in XGI.
- The connected functions on a network without nodes raise XGI's errors.
- D92: the connected functions take a DiHypergraph, whose components are the weakly connected ones.
  XGI's raise ``IDNotFound`` (its ``neighbors`` reads the ``{in, out}`` record, D40), so the oracle
  is XGI's answer for the Hypergraph of the same nodes whose edges are the directed edges' members.
- D93: ``subhypergraph`` of a DiHypergraph keeps each edge by its tail and head. XGI's adds it by its
  members and raises ``ValueError``, so it is compared with XGI only where no edge is kept.
"""

import random

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

CONNECTED = [
    "is_connected",
    "number_connected_components",
    "largest_connected_component",
]


def _random_directed(lib, seed):
    """A DiHypergraph with up to 12 nodes and 8 edges, one-sided and empty edges, and isolates."""
    rng = random.Random(seed)
    D = lib.DiHypergraph()
    D.add_nodes_from(rng.sample(range(20), rng.randint(0, 3)))
    for _ in range(rng.randint(0, 8)):
        tail = rng.sample(range(12), rng.randint(0, 3))
        head = rng.sample([n for n in range(12) if n not in tail], rng.randint(0, 2))
        D.add_edge((tail, head))
    return D


def _undirected_twin(D):
    """XGI's Hypergraph of the same nodes, in the same order, whose edges are D's members."""
    H = xgi_real.Hypergraph()
    H.add_nodes_from(list(D.nodes))
    for e in D.edges:
        H.add_edge(list(D.edges.members(e)))
    return H


def _outcome(f, *args):
    try:
        result = f(*args)
    except Exception as e:  # noqa: BLE001 - the error itself is compared
        return ("raises", type(e).__name__, str(e))
    if isinstance(result, set):
        return ("returns", sorted(result))
    return ("returns", result)


@pytest.mark.parametrize("seed", range(40))
def test_iterating_a_dihypergraph_gives_its_nodes(seed):
    ours, theirs = _random_directed(hr, seed), _random_directed(xgi_real, seed)
    assert list(ours) == list(theirs) == list(ours.nodes)


@pytest.mark.parametrize("seed", range(40))
def test_dihypergraph_components_are_the_weak_ones(seed):
    """D92: each function on D gives XGI's answer for D's undirected twin."""
    D = _random_directed(hr, seed)
    twin = _undirected_twin(_random_directed(xgi_real, seed))
    for name in CONNECTED:
        assert _outcome(getattr(hr, name), D) == _outcome(getattr(xgi_real, name), twin), name
    ours = [sorted(c) for c in hr.connected_components(D)]
    assert ours == [sorted(c) for c in xgi_real.connected_components(twin)]
    for n in list(D.nodes)[:3] + ["nope"]:
        assert _outcome(hr.node_connected_component, D, n) == _outcome(
            xgi_real.node_connected_component, twin, n
        )
    if len(D):
        X = _random_directed(xgi_real, seed)
        with pytest.raises(xgi_real.exception.IDNotFound, match="ID in not found"):
            xgi_real.is_connected(X)


@pytest.mark.parametrize("seed", range(40))
def test_largest_connected_dihypergraph(seed):
    """D92, D93: the sub-DiHypergraph on the largest weak component, its edges by tail and head."""
    D = _random_directed(hr, seed)
    if not len(D):
        with pytest.raises(ValueError, match="max"):
            hr.largest_connected_hypergraph(D)
        return
    component = hr.largest_connected_component(D)
    L = hr.largest_connected_hypergraph(D)
    assert type(L) is hr.DiHypergraph and not L.is_frozen
    assert list(L.nodes) == [n for n in D.nodes if n in component]
    expected = {e: D.edges.dimembers(e) for e in D.edges if D.edges.members(e) <= component}
    assert L.edges.dimembers(dtype=dict) == expected
    hr.largest_connected_hypergraph(D, in_place=True)
    assert list(D.nodes) == list(L.nodes)


def test_subhypergraph_of_a_dihypergraph():
    """D93: the edges whose tail and head lie in the nodes, each by its tail and head, with the
    attributes, the network attributes, and a frozen result."""
    def build(lib):
        D = lib.DiHypergraph(name="net")
        D.add_nodes_from([(1, {"c": "r"}), 2, 3, 4, 9])
        D.add_edges_from([(([1, 2], [3]), "a", {"w": 1}), (([3], [4]), "b", {}), (([], [2]), "c", {})])
        return D

    D = build(hr)
    S = hr.subhypergraph(D, nodes=[1, 2, 3, 9, "nope"])
    assert list(S.nodes) == [1, 2, 3, 9]
    assert S.edges.dimembers(dtype=dict) == {"a": ({1, 2}, {3}), "c": (set(), {2})}
    assert S.nodes[1] == {"c": "r"} and S.edges["a"] == {"w": 1} and S["name"] == "net"
    assert S.is_frozen
    assert hr.subhypergraph(D, edges=["b"]).edges.dimembers(dtype=dict) == {"b": ({3}, {4})}
    assert list(hr.subhypergraph(D, edges=["b"]).nodes) == [1, 2, 3, 4, 9]
    assert list(hr.subhypergraph(D, edges=["b"], keep_isolates=False).nodes) == [3, 4]
    assert list(hr.subhypergraph(D, nodes=[2, 3, 4], edges=["a", "b"]).edges) == ["b"]
    for kw in ({}, {"nodes": [1, 2, 3]}, {"edges": ["a"]}):
        with pytest.raises(ValueError, match="Invalid ebunch format"):
            xgi_real.subhypergraph(build(xgi_real), **kw)
    # Where no edge is kept, XGI's runs, and the two agree.
    for kw in ({"nodes": [9, 1]}, {"edges": []}, {"nodes": [4], "keep_isolates": False}):
        ours, theirs = hr.subhypergraph(D, **kw), xgi_real.subhypergraph(build(xgi_real), **kw)
        assert list(ours.nodes.items()) == list(theirs.nodes.items())
        assert list(ours.edges) == list(theirs.edges) == []


@pytest.mark.parametrize("cls", ["Hypergraph", "SimplicialComplex", "DiHypergraph"])
def test_connected_functions_of_a_network_without_nodes(cls):
    """XGI's code raises for a network without nodes; the library raises the same."""
    ours = getattr(hr, cls)()
    theirs = getattr(xgi_real, "Hypergraph" if cls == "DiHypergraph" else cls)()
    for name in CONNECTED + ["largest_connected_hypergraph"]:
        assert _outcome(getattr(hr, name), ours) == _outcome(getattr(xgi_real, name), theirs), name
    assert list(hr.connected_components(ours)) == []


@pytest.mark.parametrize("kind", ["nodes", "edges"])
@pytest.mark.parametrize("cls", ["Hypergraph", "SimplicialComplex", "DiHypergraph"])
def test_views_are_not_reversible(cls, kind):
    """``Mapping.__reversed__`` is None on XGI's views; Python's message names the type, which is
    ``hypergraph_rs.core.views.NodeView`` here and ``NodeView`` in XGI."""
    data = [([1], [2])] if cls == "DiHypergraph" else [[1, 2]]
    for lib in (hr, xgi_real):
        view = getattr(getattr(lib, cls)(data), kind)
        with pytest.raises(TypeError, match="object is not reversible"):
            reversed(view)
