"""Differential test of the view queries against the real XGI 1.1 (the oracle): ``neighbors``,
``lookup``, ``duplicate_groups``, ``duplicates``, ``maximal``, ``isolates``, ``singletons`` and
``empty`` on the node and edge views of a ``Hypergraph`` and a ``SimplicialComplex``, filtered views
included.

XGI's view queries read the whole network whatever the view filters (``duplicates``, ``lookup``,
``maximal``, ``isolates(ignore_singletons=True)``), except those it writes as ``filterby``
(``isolates()``, ``singletons``, ``empty``); ``duplicates`` keeps the first id of each group by
Python's ``sorted``, so for ids 10 and 9 it is 9 that stays. The library gives the same answers, and
builds ``neighbors``' set as XGI does, so the two iterate alike and are compared by ``repr``.

Registered divergences, tested on their own:

- D40: the directed views answer ``neighbors``, ``lookup``, ``duplicate_groups`` and ``duplicates``
  for a directed network; XGI's read each id's ``{'in': ..., 'out': ...}`` record as its members.
- D91: ``maximal`` on a network with an empty edge; XGI raises ``TypeError``.
"""

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

NETWORKS = {
    "ints": ("Hypergraph", [[1, 2], [2, 3, 4], [1, 2], [5], [2, 3, 4], [1, 2, 3, 4], [5]], [9]),
    "with-empty": ("Hypergraph", [[1, 2], [], [2, 1], [3]], [9]),
    "big-ids": ("Hypergraph", {10: [1, 2], 9: [1, 2], 3: [100], 4: [20], 11: [2, 1]}, []),
    "nodes-10-9": ("Hypergraph", [[10, 9, 1], [1, 2]], [100, 20, 3]),
    "str": ("Hypergraph", {"b": ["x", "y"], "a": ["y", "x"], "c": ["z"], "d": ["z"]}, ["w", "v"]),
    "mixed-edges": ("Hypergraph", {"b": [1, 2], 2: [1, 2], "c": [3], 0: [3]}, []),
    "mixed-nodes": ("Hypergraph", {0: [1, "a"], 1: [2]}, ["q", 7]),
    "complex": ("SimplicialComplex", [[1, 2, 3], [3, 4], [5]], [9]),
}
VIEWS = [
    ("nodes", None),
    ("edges", None),
    ("nodes", ("degree", 2, "geq")),
    ("nodes", ("degree", 1)),
    ("edges", ("order", 1)),
    ("edges", ("order", 1, "geq")),
]


def _network(lib, name):
    cls, edges, nodes = NETWORKS[name]
    H = getattr(lib, cls)(edges)
    H.add_nodes_from(nodes)
    return H


def _calls(name, kind):
    """Every query of a `kind` view of network `name`, with arguments drawn from XGI's network."""
    H = _network(xgi_real, name)
    other = list(H.edges if kind == "nodes" else H.nodes)
    calls = [("duplicates", ()), ("duplicate_groups", ())]
    calls += [("lookup", (other[: i + 1],)) for i in range(min(3, len(other)))]
    calls += [("lookup", ([],)), ("lookup", (["nope"],)), ("lookup", ([[1]],)), ("lookup", (5,))]
    for idx in list(getattr(H, kind))[:4] + ["nope"]:
        calls += [("neighbors", (idx,)), ("neighbors", (idx, 2)), ("neighbors", (idx, 0))]
    if kind == "nodes":
        calls += [("isolates", ()), ("isolates", (True,))]
    else:
        calls += [("singletons", ()), ("empty", ())]
        if not any(len(m) == 0 for m in H.edges.members(dtype=list)):
            calls += [("maximal", ()), ("maximal", (True,))]  # with an empty edge: D91
    return calls


def _outcome(lib, name, kind, filt, method, args):
    view = getattr(_network(lib, name), kind)
    if filt:
        view = view.filterby(*filt)
    try:
        result = getattr(view, method)(*args)
    except Exception as e:  # noqa: BLE001 - the error itself is compared
        return ("raises", type(e).__name__, str(e))
    if method == "duplicate_groups":
        return ("returns", [repr(g) for g in result])
    return ("returns", repr(result))


@pytest.mark.parametrize("kind, filt", VIEWS)
@pytest.mark.parametrize("name", sorted(NETWORKS))
def test_view_query_is_xgis(name, kind, filt):
    mismatches = [
        (method, args, ours, theirs)
        for method, args in _calls(name, kind)
        if (ours := _outcome(hr, name, kind, filt, method, args))
        != (theirs := _outcome(xgi_real, name, kind, filt, method, args))
    ]
    assert mismatches == []


def test_duplicates_keep_the_smallest_id_as_xgi_does():
    """Ids 10 and 9 duplicate each other: XGI keeps 9, the first by `sorted`, though 10 came first."""
    H = hr.Hypergraph({10: [1, 2], 9: [1, 2]})
    assert list(H.edges.duplicates()) == [10] == list(xgi_real.Hypergraph({10: [1, 2], 9: [1, 2]}).edges.duplicates())


def test_maximal_with_an_empty_edge():
    """D91: the empty edge is held by every edge; XGI raises on any network that has one."""
    edges = [[1, 2], [2, 3, 4], [1, 2], [5], [2, 3, 4], [1, 2, 3, 4], [5], []]
    H = hr.Hypergraph(edges)
    assert list(H.edges.maximal()) == [3, 5, 6]
    assert list(H.edges.maximal(strict=True)) == [5]
    assert list(H.edges.filterby("order", 1).maximal()) == [3, 5, 6]
    assert list(hr.Hypergraph([[], []]).edges.maximal()) == [0, 1]
    assert list(hr.Hypergraph([[], []]).edges.maximal(strict=True)) == []
    assert list(hr.Hypergraph([[]]).edges.maximal(strict=True)) == [0]
    S = hr.SimplicialComplex([[1, 2, 3]])
    S.add_simplex([])
    assert list(S.edges.maximal()) == [0]
    for strict in (False, True):
        with pytest.raises(TypeError, match="reduce"):
            xgi_real.Hypergraph(edges).edges.maximal(strict=strict)


DIRECTED = [([1, 2], [3]), ([3], [1, 2]), ([2, 1], [3]), ([4], [5]), ([5], [4])]


def _directed(lib):
    D = lib.DiHypergraph(DIRECTED)
    D.add_node(9)
    return D


def test_directed_neighbors_read_tail_and_head_together():
    """D40: neighbors counts an edge or a node in the tail or the head."""
    D = _directed(hr)
    assert D.nodes.neighbors(1) == {2, 3} == D.nodes.neighbors(1, 3)
    assert D.nodes.neighbors(1, 4) == set()
    assert D.nodes.neighbors(4) == {5}
    assert D.nodes.neighbors(9) == set()
    assert D.edges.neighbors(0) == {1, 2} == D.edges.neighbors(0, 3)
    assert D.edges.neighbors(3) == {4}
    assert D.edges.filterby("order", 1).neighbors(0) == {1, 2}
    for view, missing in ((D.nodes, "zz"), (D.edges, 99)):
        with pytest.raises(hr.exception.IDNotFound, match=f"ID {missing} not found"):
            view.neighbors(missing)
    X = _directed(xgi_real)
    for view, idx in ((X.nodes, 1), (X.edges, 0)):
        with pytest.raises(xgi_real.exception.IDNotFound, match="ID in not found"):
            view.neighbors(idx)


def test_directed_lookup_reads_tail_and_head_together():
    """D40: lookup finds the ids whose members (or memberships), tail and head together, are the set."""
    D = _directed(hr)
    assert list(D.edges.lookup([1, 2, 3])) == [0, 1, 2] == list(D.edges.lookup({3, 2, 1}))
    assert list(D.edges.lookup([1, 2])) == []
    assert list(D.edges.lookup(["x"])) == []
    assert list(D.edges.filterby("order", 1).lookup([3, 2, 1])) == [0, 1, 2]
    assert list(D.nodes.lookup([0, 1, 2])) == [1, 2, 3]
    assert list(D.nodes.lookup([])) == [9]
    for bad, message in (([[1]], "unhashable"), (5, "not iterable")):
        with pytest.raises(TypeError, match=message):
            D.edges.lookup(bad)
    X = _directed(xgi_real)
    assert list(X.edges.lookup([1, 2, 3])) == [] == list(X.nodes.lookup([0, 1, 2]))


def test_directed_duplicates_respect_direction():
    """D40: two edges are duplicates when their tails and their heads agree; two nodes when their
    in-edges and their out-edges do. XGI puts every id in one group."""
    D = _directed(hr)
    assert [list(g) for g in D.edges.duplicate_groups()] == [[0, 2]]
    assert list(D.edges.duplicates()) == [2]
    assert [list(g) for g in D.nodes.duplicate_groups()] == [[1, 2]]
    assert list(D.nodes.duplicates()) == [2]
    assert list(D.edges.filterby("order", 1).duplicates()) == [2]
    assert type(D.edges.duplicates()) is type(D.edges)
    assert type(D.nodes.duplicate_groups()[0]) is type(D.nodes)
    E = hr.DiHypergraph({"b": ([1], [2]), "a": ([1], [2]), 0: ([1], [2])})
    assert list(E.edges.duplicates()) == ["a", 0]  # ids that do not compare: all but the first added
    assert hr.DiHypergraph().edges.duplicate_groups() == []
    X = _directed(xgi_real)
    assert [list(g) for g in X.edges.duplicate_groups()] == [[0, 1, 2, 3, 4]]
    assert list(X.nodes.duplicates()) == [2, 3, 4, 5, 9]
