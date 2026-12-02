"""Differential test of the ids XGI refuses, ``None`` and unhashable objects, against the real XGI 1.1
(the oracle), on every way of adding a node, an edge or a simplex.

- The error is XGI's, type and message (``XGIError("None cannot be a node or edge")``,
  ``add_simplex``'s ``ValueError``, ``add_edges_from``'s ``"Invalid ebunch format"``, or Python's own
  ``TypeError`` for an unhashable id).
- D7: the network afterwards is what XGI builds from the items before the refused one. XGI raises the
  same error after storing the refused edge part-way, so its own network is compared only for the
  entry points where it stores nothing of it (``XGI_LEAVES_PART``).
- No id is left behind: an id tried is in the network exactly when it is a node, and the next automatic
  id is the one XGI gives when the refused edge is never tried.
- The duplicate-id warnings print XGI's text.
"""

import warnings

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

BASE = {
    "H": ("Hypergraph", [[7, 8]]),
    "D": ("DiHypergraph", [([7], [8])]),
    "S": ("SimplicialComplex", [[7, 8]]),
}


def _nothing(n):
    pass


# (label, network, the call, the same call without the refused item). The network "-" is a constructor
# call, given the library.
NONE_CASES = [
    ("H.add_node(None)", "H", lambda n: n.add_node(None), _nothing),
    ("H.add_nodes_from([1, None, 2])", "H", lambda n: n.add_nodes_from([1, None, 2]), lambda n: n.add_nodes_from([1])),
    ("H.add_nodes_from([(None, {...})])", "H", lambda n: n.add_nodes_from([(None, {"a": 1})]), _nothing),
    ("H.add_edge([1, None, 2])", "H", lambda n: n.add_edge([1, None, 2]), _nothing),
    ("H.add_edge([None, 1], idx=5)", "H", lambda n: n.add_edge([None, 1], idx=5), _nothing),
    ("H.add_edges_from([[1], [2, None]])", "H", lambda n: n.add_edges_from([[1], [2, None]]),
     lambda n: n.add_edges_from([[1]])),
    ("H.add_edges_from({5: [1], None: [2]})", "H", lambda n: n.add_edges_from({5: [1], None: [2]}),
     lambda n: n.add_edges_from({5: [1]})),
    ("H.add_edges_from({9: [1, None]})", "H", lambda n: n.add_edges_from({9: [1, None]}), _nothing),
    ("H.add_edges_from([([1], 5), ([2], None)])", "H", lambda n: n.add_edges_from([([1], 5), ([2], None)]),
     lambda n: n.add_edges_from([([1], 5)])),
    ("H.add_edges_from([([1], None, {...})])", "H", lambda n: n.add_edges_from([([1], None, {"a": 1})]), _nothing),
    ("H.add_edges_from([([1, None], {...})])", "H", lambda n: n.add_edges_from([([1, None], {"a": 1})]), _nothing),
    ("H.add_node_to_edge(0, None)", "H", lambda n: n.add_node_to_edge(0, None), _nothing),
    ("H.add_node_to_edge(9, None)", "H", lambda n: n.add_node_to_edge(9, None), _nothing),
    ("H.add_node_to_edge(None, 1)", "H", lambda n: n.add_node_to_edge(None, 1), _nothing),
    ("H.update(nodes=[None])", "H", lambda n: n.update(nodes=[None]), _nothing),
    ("H.update(edges=[[None]])", "H", lambda n: n.update(edges=[[None]]), _nothing),
    ("Hypergraph([[1], [None]])", "-", lambda lib: lib.Hypergraph([[1], [None]]), None),
    ("Hypergraph({None: [1]})", "-", lambda lib: lib.Hypergraph({None: [1]}), None),
    ("D.add_node(None)", "D", lambda n: n.add_node(None), _nothing),
    ("D.add_nodes_from([1, None])", "D", lambda n: n.add_nodes_from([1, None]), lambda n: n.add_nodes_from([1])),
    ("D.add_edge(([1, None], [2]))", "D", lambda n: n.add_edge(([1, None], [2])), _nothing),
    ("D.add_edge(([1], [2, None]))", "D", lambda n: n.add_edge(([1], [2, None])), _nothing),
    ("D.add_edges_from([([1], [None])])", "D", lambda n: n.add_edges_from([([1], [None])]), _nothing),
    ("D.add_edges_from({None: ([1], [2])})", "D", lambda n: n.add_edges_from({None: ([1], [2])}), _nothing),
    ("D.add_edges_from({9: ([1], [None])})", "D", lambda n: n.add_edges_from({9: ([1], [None])}), _nothing),
    ("D.add_edges_from([(([1], [2]), None)])", "D", lambda n: n.add_edges_from([(([1], [2]), None)]), _nothing),
    ("D.add_node_to_edge(0, None, 'in')", "D", lambda n: n.add_node_to_edge(0, None, "in"), _nothing),
    ("D.add_node_to_edge(9, None, 'out')", "D", lambda n: n.add_node_to_edge(9, None, "out"), _nothing),
    ("DiHypergraph([([None], [1])])", "-", lambda lib: lib.DiHypergraph([([None], [1])]), None),
    ("S.add_node(None)", "S", lambda n: n.add_node(None), _nothing),
    ("S.add_nodes_from([None])", "S", lambda n: n.add_nodes_from([None]), _nothing),
    ("S.add_simplex([1, None])", "S", lambda n: n.add_simplex([1, None]), _nothing),
    ("S.add_simplices_from([[1, None]])", "S", lambda n: n.add_simplices_from([[1, None]]), _nothing),
    ("S.add_simplices_from([[1, 2, 4], [3, None]])", "S", lambda n: n.add_simplices_from([[1, 2, 4], [3, None]]),
     lambda n: n.add_simplices_from([[1, 2, 4]])),
    ("S.add_simplices_from([([1, 2], None)])", "S", lambda n: n.add_simplices_from([([1, 2], None)]), _nothing),
    ("S.add_simplices_from({'a': [1, None]})", "S", lambda n: n.add_simplices_from({"a": [1, None]}), _nothing),
    ("SimplicialComplex([[1, None]])", "-", lambda lib: lib.SimplicialComplex([[1, None]]), None),
]

UNHASHABLE_CASES = [
    ("H.add_node([1])", "H", lambda n: n.add_node([1]), _nothing),
    ("H.add_edge([1, [2]])", "H", lambda n: n.add_edge([1, [2]]), _nothing),
    ("H.add_edges_from([[1], [2, [3]]])", "H", lambda n: n.add_edges_from([[1], [2, [3]]]),
     lambda n: n.add_edges_from([[1]])),
    ("H.add_edges_from([([1, [2]], 5)])", "H", lambda n: n.add_edges_from([([1, [2]], 5)]), _nothing),
    ("H.add_node_to_edge(0, [1])", "H", lambda n: n.add_node_to_edge(0, [1]), _nothing),
    ("D.add_edge(([1], [[2]]))", "D", lambda n: n.add_edge(([1], [[2]])), _nothing),
    ("D.add_edges_from([([1], [[2]])])", "D", lambda n: n.add_edges_from([([1], [[2]])]), _nothing),
    ("S.add_simplices_from([[1, [2]]])", "S", lambda n: n.add_simplices_from([[1, [2]]]), _nothing),
]

XGI_LEAVES_PART = {
    "H.add_edge([1, None, 2])",
    "H.add_edge([None, 1], idx=5)",
    "H.add_edges_from([[1], [2, None]])",
    "H.add_edges_from({9: [1, None]})",
    "H.add_edges_from([([1, None], {...})])",
    "H.add_node_to_edge(9, None)",
    "H.update(edges=[[None]])",
    "D.add_edge(([1, None], [2]))",
    "D.add_edge(([1], [2, None]))",
    "D.add_edges_from([([1], [None])])",
    "D.add_edges_from({9: ([1], [None])})",
    "D.add_node_to_edge(9, None, 'out')",
    "S.add_simplex([1, None])",
    "S.add_simplices_from([[1, None]])",
    "S.add_simplices_from([[1, 2, 4], [3, None]])",
    "S.add_simplices_from({'a': [1, None]})",
    "D.add_edge(([1], [[2]]))",
}
"""The entry points where XGI raises after storing part of the refused edge (D7)."""

TRIED = [1, 2, 3, 4, 5, 7, 8, 9]


def _make(lib, kind):
    cls, data = BASE[kind]
    return getattr(lib, cls)(data)


def _state(net):
    """The nodes in order, with attributes, and each edge's members as sorted strings (None sorts)."""

    def strs(ms):
        return sorted(map(repr, ms))

    nodes = list(net.nodes.items())
    if isinstance(net, (hr.DiHypergraph, xgi_real.DiHypergraph)):
        edges = {e: (strs(t), strs(h)) for e, (t, h) in net.edges.dimembers(dtype=dict).items()}
    else:
        edges = {e: strs(m) for e, m in net.edges.members(dtype=dict).items()}
    return nodes, edges, list(net.edges.items())


def _xgi_raw(net):
    """XGI's network as stored: its views fail on the edge XGI leaves part-way (D7)."""

    def strs(ms):
        return sorted(map(repr, ms))

    edges = {
        e: (strs(m["in"]), strs(m["out"])) if isinstance(m, dict) else strs(m) for e, m in net._edge.items()
    }
    return list(net._node), edges


def _raises(f, *args):
    try:
        f(*args)
    except Exception as e:  # noqa: BLE001 - the error itself is compared
        return type(e).__name__, str(e)
    return None


def _add_one_more(net):
    if isinstance(net, (hr.DiHypergraph, xgi_real.DiHypergraph)):
        net.add_edge(([20], [21]))
    elif isinstance(net, (hr.SimplicialComplex, xgi_real.SimplicialComplex)):
        net.add_simplex([20, 21])
    else:
        net.add_edge([20, 21])
    return list(net.edges)


@pytest.mark.parametrize(
    "label, kind, call, before",
    NONE_CASES + UNHASHABLE_CASES,
    ids=[c[0] for c in NONE_CASES + UNHASHABLE_CASES],
)
def test_a_refused_id_raises_xgis_error_and_adds_nothing_of_its_edge(label, kind, call, before):
    warnings.simplefilter("ignore")
    if kind == "-":
        ours, theirs = _raises(call, hr), _raises(call, xgi_real)
        assert ours is not None and ours == theirs
        return
    net, xnet, expected = _make(hr, kind), _make(xgi_real, kind), _make(xgi_real, kind)
    ours, theirs = _raises(call, net), _raises(call, xnet)
    assert ours is not None and ours == theirs
    before(expected)
    assert _state(net) == _state(expected)
    assert (_xgi_raw(xnet) != _xgi_raw(expected)) == (label in XGI_LEAVES_PART)
    for x in TRIED:
        assert (x in net) == (x in net.nodes), x
    assert _add_one_more(net) == _add_one_more(expected)


def test_xgi_leaves_part_names_only_measured_cases():
    labels = {c[0] for c in NONE_CASES + UNHASHABLE_CASES}
    assert XGI_LEAVES_PART <= labels


def test_a_dropped_simplex_with_a_none_face_adds_no_face():
    """With ``max_order`` the simplex is dropped and its faces are added after the loop; a face holding
    None refuses them all. XGI raises the same error after adding some of them."""
    for lib in (hr, xgi_real):
        S = lib.SimplicialComplex([[7, 8]])
        with pytest.raises(xgi_real.exception.XGIError if lib is xgi_real else hr.exception.XGIError,
                           match="None cannot be a node or edge"):
            S.add_simplices_from([[1, 2, None]], max_order=1)
        if lib is hr:
            assert list(S.nodes) == [7, 8] and list(S.edges) == [0]
            assert 1 not in S and 2 not in S


@pytest.mark.parametrize("kind", ["H", "D", "S"])
def test_looking_up_none_agrees(kind):
    outcomes = []
    for lib in (hr, xgi_real):
        net = _make(lib, kind)
        row = [None in net, None in net.nodes, None in net.edges]
        for f in (lambda: net.nodes[None], lambda: net.edges[None], lambda: net.remove_node(None),
                  lambda: net.nodes.neighbors(None), lambda: net.nodes.memberships(None)):
            row.append(_raises(f))
        outcomes.append(row)
    assert outcomes[0] == outcomes[1]


def _warnings(f):
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        f()
    return [str(w.message) for w in caught]


def test_duplicate_id_warnings_print_xgis_text():
    def hypergraph(lib):
        H = lib.Hypergraph([[1, 2]])
        H.add_edge([3, 4], idx=0)
        H.add_edges_from([([5], 0)])
        H.add_edges_from([([5], 0, {"a": 1})])
        H.add_edges_from({0: [6, 7]})
        H.add_edges_from({0: (6, 7)})
        H.add_edges_from([(range(3), 0)])

    def directed(lib):
        D = lib.DiHypergraph([([1], [2])])
        D.add_edge(([3], [4]), idx=0)
        D.add_edges_from([(([5], [6]), 0)])
        D.add_edges_from({0: ([5], [6])})

    def simplicial(lib):
        S = lib.SimplicialComplex([[1, 2]])
        S.add_simplex(["c", "d"], idx=0)
        S.add_simplices_from([(["a", "b"], 0)])
        S.add_simplices_from([((3, 4), 0, {})])
        S.add_simplices_from({0: [5, 6]})

    for f in (hypergraph, directed, simplicial):
        assert _warnings(lambda: f(hr)) == _warnings(lambda: f(xgi_real)), f.__name__
