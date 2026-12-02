"""Differential test of a network's internal mappings, ``_node``, ``_edge``, ``_node_attr`` and ``_edge_attr``,
against the real XGI 1.1 (the oracle).

- Read, each mapping holds what XGI's ``IDDict`` holds, in XGI's order and with XGI's value types, on all three
  classes, and a lookup raises ``IDDict``'s errors.
- D27: each is a live mapping over the network. A write changes the network through its own methods, so the
  network stays consistent: after ``H._edge[e] = members`` the members list ``e`` among their edges, where
  XGI's raw write leaves ``_node`` as it was. A copy is a plain dict.
- An attribute dict assigned is the node's or edge's dict itself, as in XGI.
"""

import copy
import pickle
import random

import pytest

xgi = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402
from hypergraph_rs.exception import IDNotFound, XGIError  # noqa: E402

KINDS = ["_node", "_edge", "_node_attr", "_edge_attr"]


def _random_edges(seed, directed=False):
    """Edges over int, str and tuple ids, each led by an int so that XGI's format sniffing reads a list of
    members."""
    rng = random.Random(seed)
    nodes = list(range(12)) + ["a", "b", (1, 2)]

    def members(k):
        first = rng.randrange(12)
        return [first] + rng.sample([n for n in nodes if n != first], k - 1)

    edges = []
    for _ in range(rng.randint(0, 10)):
        if directed:
            edges.append((members(rng.randint(1, 3)), members(rng.randint(1, 3))))
        else:
            edges.append(members(rng.randint(1, 4)))
    return edges


def _build(lib, cls, seed):
    edges = _random_edges(seed, directed=cls == "DiHypergraph")
    net = getattr(lib, cls)(edges)
    net.add_node("iso", color="red")
    for i, e in enumerate(net.edges):
        net.set_edge_attributes({e: {"w": i}})
    return net


def _plain(mapping):
    return [(k, v) for k, v in mapping.items()]


@pytest.mark.parametrize("seed", range(20))
@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph", "SimplicialComplex"])
def test_reads_equal_xgi(cls, seed):
    ours, theirs = _build(hr, cls, seed), _build(xgi, cls, seed)
    for kind in KINDS:
        o, t = getattr(ours, kind), getattr(theirs, kind)
        assert _plain(o) == _plain(t), kind
        if kind.endswith("_attr"):
            # D96: XGI's attribute dicts are IDDicts, the library's plain dicts.
            assert {type(v) for v in o.values()} <= {dict}
            assert {type(v).__name__ for v in t.values()} <= {"IDDict"}
        else:
            assert [type(v) for v in o.values()] == [type(v) for v in t.values()], kind
        assert len(o) == len(t) and list(o) == list(t)
        assert o == dict(t) and dict(t) == o
        assert o.copy() == t.copy() and type(o.copy()) is dict
        for key in list(t)[:3]:
            assert o[key] == t[key] and (key in o) and o.get(key) == t.get(key)


@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph", "SimplicialComplex"])
def test_lookup_errors_are_iddicts(cls):
    for lib in (hr, xgi):
        net = getattr(lib, cls)()
        for kind in KINDS:
            m = getattr(net, kind)
            with pytest.raises(KeyError) as e:
                m["missing"]
            assert type(e.value).__name__ == "IDNotFound" and e.value.args == ("ID missing not found",)
            assert m.get("missing", 7) == 7 and "missing" not in m
            with pytest.raises(TypeError, match="unhashable type: 'list'"):
                m[[0, 1]]


@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph", "SimplicialComplex"])
@pytest.mark.parametrize("kind", KINDS)
def test_write_errors_are_iddicts(cls, kind):
    net = getattr(hr, cls)()
    m = getattr(net, kind)
    with pytest.raises(XGIError, match="None cannot be a node or edge"):
        m[None] = set()
    with pytest.raises(TypeError, match=r"ID \[0, 1, 2\] not a valid type"):
        m[[0, 1, 2]] = [0, 1]
    with pytest.raises(IDNotFound, match="ID test not found"):
        del m["test"]
    assert len(m) == 0


def test_xgi_iddict_test():
    """XGI's own ``utils/test_utilities.py::test_iddict``, its network half."""
    H = hr.Hypergraph([[1, 2, 3], [4], [5, 6], [6, 7, 8]])
    assert H.edges[0] == dict()
    with pytest.raises(XGIError):
        H._edge[None] = {1, 2, 3}
    with pytest.raises(IDNotFound):
        del H._node["test"]
    with pytest.raises(TypeError):
        H._node[[0, 1, 2]] = [0, 1]


def test_edge_writes_keep_the_network_consistent():
    ours, theirs = hr.Hypergraph([[1, 2, 3], [3, 4]]), xgi.Hypergraph([[1, 2, 3], [3, 4]])
    for net in (ours, theirs):
        net._edge[2] = set()  # XGI's test_cleanup_empties
        net._edge_attr[2] = {}
        net._edge[0] = {1, 5}
        net._edge[7] = {4, 9}
    assert dict(ours._edge) == dict(theirs._edge) == {0: {1, 5}, 1: {3, 4}, 2: set(), 7: {4, 9}}
    # XGI's raw writes leave _node behind: node 5 and 9 are no nodes, 2 and 3 still list edge 0.
    assert 5 not in theirs._node and theirs._node[2] == {0}
    assert dict(ours._node) == {1: {0}, 2: set(), 3: {1}, 4: {1, 7}, 5: {0}, 9: {7}}
    assert ours.edges.members() == {0: {1, 5}, 1: {3, 4}, 2: set(), 7: {4, 9}}
    assert list(ours.edges) == [0, 1, 2, 7]  # edge 0 kept its place
    assert ours._edge_uid == 8  # an id given advances the counter, as add_edge's does
    del ours._edge[0]
    assert 0 not in ours.edges and ours._node[1] == set()
    clean = ours.cleanup(connected=False, relabel=False, in_place=False)
    assert clean.num_edges == 2 and set(clean.edges.empty()) == set()


def test_node_writes_keep_the_network_consistent():
    H = hr.Hypergraph([[1, 2], [2, 3]])
    H._node[2] = {1, 5}
    assert H.edges.members() == {0: {1}, 1: {2, 3}, 5: {2}}
    H._node[9] = []
    assert 9 in H.nodes and H._node[9] == set()
    del H._node[2]
    assert 2 not in H.nodes and H.edges.members() == {0: {1}, 1: {3}, 5: set()}  # no edge goes with it


def test_directed_writes():
    D = hr.DiHypergraph([([1], [2]), ([2], [3])])
    D._edge[0] = {"in": {1, 4}, "out": {2}}
    D._edge[5] = {"in": [3], "out": [1]}
    assert D.edges.dimembers() == {0: ({1, 4}, {2}), 1: ({2}, {3}), 5: ({3}, {1})}
    D._node[2] = {"in": {1}, "out": {5}}
    assert D._edge[0] == {"in": {1, 4}, "out": set()}
    assert D._edge[1] == {"in": set(), "out": {2, 3}} and D._edge[5] == {"in": {2, 3}, "out": {1}}
    del D._edge[1]
    assert list(D.edges) == [0, 5]


def test_simplicial_writes_keep_the_complex_closed():
    S = hr.SimplicialComplex([[1, 2, 3]])
    n = S.num_edges
    S._edge[n] = {3, 4}
    assert S.has_simplex([3, 4]) and 4 in S.nodes
    with pytest.raises(XGIError, match="cannot be changed"):
        S._edge[0] = {1, 4}
    with pytest.raises(XGIError, match="cannot be changed"):
        S._node[1] = set()
    S._node[7] = set()
    assert 7 in S.nodes
    del S._node[3]
    assert all(3 not in m for m in S.edges.members().values())


def test_attribute_dicts_are_the_networks_own():
    for cls in ("Hypergraph", "DiHypergraph", "SimplicialComplex"):
        net = getattr(hr, cls)()
        net.add_node(1)
        d = {"color": "red"}
        net._node_attr[1] = d
        assert net.nodes[1] is d and net._node_attr[1] is d
        d["size"] = 3
        assert net.nodes[1]["size"] == 3
        with pytest.raises(TypeError, match="go with it"):
            del net._node_attr[1]
        with pytest.raises(IDNotFound):
            net._node_attr[2] = {}
        with pytest.raises(TypeError):
            net._node_attr[1] = [("a", 1)]


def test_copies_are_plain_dicts():
    H = hr.Hypergraph([[1, 2], [2, 3]])
    for kind in KINDS:
        m = getattr(H, kind)
        for c in (copy.copy(m), copy.deepcopy(m), pickle.loads(pickle.dumps(m)), m.copy(), m + {}):
            assert type(c) is dict and c == dict(m)
    snapshot = H._edge.copy()
    H.add_edge([4])
    assert len(snapshot) == 2 and len(H._edge) == 3


def _outcome(make, add):
    net = make()
    try:
        add(net)
    except Exception as e:  # noqa: BLE001 - the outcome is compared
        return type(e).__name__, str(e)
    members = net.edges.dimembers() if hasattr(net.edges, "dimembers") else net.edges.members()
    return "ok", members, net.edges.attrs.asdict()


# The first item decides the format of a bunch; each of these is read as XGI reads it.
FORMAT_CASES = [
    ("Hypergraph", [["a", 4, 5, "b"]]),  # a str first member and no format: XGI's error
    ("Hypergraph", [["ab", 1]]),
    ("Hypergraph", [[(1, 2), [3]]]),  # an unhashable second item is attributes: dict.update's error
    ("Hypergraph", [[(1,), 2, 3]]),
    ("Hypergraph", [((1, 2), [("w", 1)])]),  # attributes as a list of pairs
    ("Hypergraph", [((1, 2), "e", [("w", 1)])]),
    ("DiHypergraph", [(([1], [2]), [("w", 1)])]),
    ("DiHypergraph", [(([1], [2]), "e", [("w", 1)])]),
    ("DiHypergraph", [(([1], [2]), "e", 3)]),
    ("SimplicialComplex", [((1, 2), [("w", 1)])]),
    ("SimplicialComplex", [((1, 2, 3), "e", [("w", 1)])]),
    ("SimplicialComplex", [["a", 4, 5, "b"]]),
]


@pytest.mark.parametrize("cls, bunch", FORMAT_CASES, ids=str)
def test_bulk_add_reads_xgis_formats(cls, bunch):
    method = "add_simplices_from" if cls == "SimplicialComplex" else "add_edges_from"
    ours = _outcome(getattr(hr, cls), lambda n: getattr(n, method)(bunch))
    theirs = _outcome(getattr(xgi, cls), lambda n: getattr(n, method)(bunch))
    assert ours == theirs


@pytest.mark.parametrize(
    "cls, bunch, ours, theirs",
    [
        ("Hypergraph", [[(1,), 2, 3, 4]], ("XGIError", "Invalid ebunch format"), "UnboundLocalError"),
        ("DiHypergraph", [(([1], [2]),)], ("ValueError", "Invalid ebunch format"), "IndexError"),
        ("SimplicialComplex", [[(1,), 2, 3, 4]], ("ValueError", "Invalid ebunch format"), "UnboundLocalError"),
    ],
    ids=str,
)
def test_a_first_item_of_no_format(cls, bunch, ours, theirs):
    """D97: XGI fails on a variable it never set, or on an index past the item."""
    method = "add_simplices_from" if cls == "SimplicialComplex" else "add_edges_from"
    assert _outcome(getattr(hr, cls), lambda n: getattr(n, method)(bunch)) == ours
    assert _outcome(getattr(xgi, cls), lambda n: getattr(n, method)(bunch))[0] == theirs


def test_internal_mappings_read_as_dicts():
    """XGI's internal mappings are dicts, so the constructors and the bulk adds read them as dicts."""
    for lib in (hr, xgi):
        H = lib.Hypergraph([[1, 2], [2, 3, 4]])
        H.add_edge([9], idx="x")
        assert lib.Hypergraph(H._edge).edges.members() == {0: {1, 2}, 1: {2, 3, 4}, "x": {9}}
        H2 = lib.Hypergraph()
        H2.add_edges_from(H._edge)
        assert H2.edges.members() == {0: {1, 2}, 1: {2, 3, 4}, "x": {9}}
        assert lib.Hypergraph(H._node).edges.members() == {1: {0}, 2: {0, 1}, 3: {1}, 4: {1}, 9: {"x"}}
        assert lib.SimplicialComplex(H._edge).num_edges == 6


def test_attribute_dicts_are_plain_dicts():
    """D96: XGI's attribute dicts are IDDicts, which treat an attribute name as an id."""
    for lib, missing, none_key in ((hr, "KeyError", None), (xgi, "IDNotFound", "XGIError")):
        H = lib.Hypergraph([[1, 2]])
        H.set_node_attributes({1: {"a": 1}})
        with pytest.raises(KeyError) as e:
            H.nodes[1]["color"]
        assert type(e.value).__name__ == missing
        if none_key is None:
            H.nodes[1][None] = 1
            assert H.nodes[1] == {"a": 1, None: 1}
        else:
            with pytest.raises(Exception) as e:
                H.nodes[1][None] = 1
            assert type(e.value).__name__ == none_key
