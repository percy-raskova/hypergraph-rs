"""Differential test of HIF, `update`, `update_uid_counter`, `geometric`, the view reprs, `dual` and
the missing-id errors against the real XGI 1.1 (the test-only oracle).

Random hypergraphs, simplicial complexes and directed hypergraphs, with integer and string ids,
attributes (NaN and nested dicts among them), isolated nodes and empty edges, go through
`to_hif_dict`, `from_hif_dict`, `write_hif` / `read_hif` (compressed too) and the collection
functions of both libraries. Attribute values are compared by type and in key order, a NaN equal to
a NaN. Registered divergences are compared as the register says: D55 (a
complex read from HIF keeps its metadata), D61 (HIF records come in the network's order, XGI's in
set order, so records are compared as multisets and the library's order is checked on its own), D62
(`geometric` refuses a p outside [0, 1]) and D63 (an unknown network-type raises XGIError).
"""

import json
import math
import random
import warnings

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(15)


def _both(build):
    """`build(lib)` on each library, warnings and errors included; (ours, theirs)."""
    out = []
    for lib in (hr, xgi_real):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            try:
                value = ("ok", build(lib))
            except Exception as e:  # noqa: BLE001 - the exception is what is compared
                value = ("err", type(e).__name__, str(e))
        out.append((value, [str(w.message) for w in caught]))
    return out


def _state(N):
    if isinstance(N, (hr.DiHypergraph, xgi_real.DiHypergraph)):
        members = N.edges.dimembers(dtype=dict)
    else:
        members = N.edges.members(dtype=dict)
    return (
        type(N).__name__,
        list(N.nodes),
        members,
        {n: _canonical(dict(N.nodes[n])) for n in N.nodes},
        {e: _canonical(dict(N.edges[e])) for e in N.edges},
        dict(N._net_attr),
        N._edge_uid,
    )


def _ids(rng, n, prefix):
    if rng.random() < 0.5:
        return list(range(n))
    return [f"{prefix}{i}" for i in range(n)]


def _attr(rng, i):
    roll = rng.random()
    if roll < 0.4:
        return {}
    if roll < 0.6:
        return {"w": i, "nan": float("nan")}
    if roll < 0.8:
        return {"c": f"x{i}", "nested": {"v": float("nan"), "k": i}}
    return {"w": i / 3}


def _network(L, kind, seed):
    rng = random.Random(seed)
    nodes = _ids(rng, rng.randint(3, 8), "n")
    if kind == "directed":
        N = L.DiHypergraph(name=f"d{seed}")
        for i in range(rng.randint(1, 5)):
            tail = rng.sample(nodes, rng.randint(0, 3))
            head = rng.sample(nodes, rng.randint(0 if tail else 1, 3))
            N.add_edge((tail, head), **_attr(rng, i))
    elif kind == "asc":
        N = L.SimplicialComplex(name=f"s{seed}")
        N.add_simplices_from([rng.sample(nodes, rng.randint(2, 3)) for _ in range(rng.randint(1, 3))])
        N.set_edge_attributes({e: _attr(rng, i) for i, e in enumerate(N.edges)})
    else:
        N = L.Hypergraph(name=f"h{seed}", x=seed)
        for i in range(rng.randint(1, 5)):
            N.add_edge(rng.sample(nodes, rng.randint(1, min(4, len(nodes)))), **_attr(rng, i))
        N.add_edge([], idx="empty", w=1)
        N.add_edge([], idx="bare")
    N.add_node("lonely", c=1)
    N.add_node("plain")
    N.set_node_attributes({list(N.nodes)[0]: _attr(rng, 9) or {"a": 0}})
    return N


def _canonical(value):
    """A value with each NaN as a marker that equals another, so that equal values compare equal;
    types and the order of a dict's keys are kept."""
    if isinstance(value, float) and math.isnan(value):
        return ("nan",)
    if isinstance(value, dict):
        return ("dict", [(_canonical(k), _canonical(v)) for k, v in value.items()])
    if isinstance(value, (list, tuple)):
        return (type(value).__name__, [_canonical(v) for v in value])
    return value


def _records(records):
    return sorted(repr(_canonical(r)) for r in records)


def _hif_summary(d):
    """The HIF dict with every list of records as a multiset (D61)."""
    return {
        key: (_records(value) if key in ("nodes", "edges", "incidences") else _canonical(value))
        for key, value in d.items()
    }


KINDS = ["undirected", "asc", "directed"]


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kind", KINDS)
@pytest.mark.parametrize("convert_nans", [False, True])
def test_to_hif_dict_holds_xgis_records(kind, seed, convert_nans):
    ours, theirs = _both(lambda L: _hif_summary(L.to_hif_dict(_network(L, kind, seed), convert_nans)))
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kind", KINDS)
def test_to_hif_dict_lists_records_in_the_networks_order(kind, seed):
    """D61: nodes in `N.nodes` order, edges in `N.edges` order, incidences edge by edge."""
    N = _network(hr, kind, seed)
    d = hr.to_hif_dict(N)
    isolates = set(N.nodes.isolates())
    assert [r["node"] for r in d.get("nodes", [])] == [
        n for n in N.nodes if n in isolates or N.nodes[n]
    ]
    empty = set(N.edges.empty())
    assert [r["edge"] for r in d.get("edges", [])] == [e for e in N.edges if e in empty or N.edges[e]]
    assert [(r["node"], r["edge"]) for r in d["incidences"]] == [
        p[:2] for p in hr.to_bipartite_edgelist(N)
    ]
    # XGI's record shape: "attrs" before the id, and no "attrs" key without attributes
    for r in d.get("nodes", []):
        assert list(r) == (["attrs", "node"] if N.nodes[r["node"]] else ["node"])


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kind", KINDS)
def test_from_hif_dict_builds_what_xgi_builds(kind, seed):
    data = json.loads(json.dumps(xgi_real.to_hif_dict(_network(xgi_real, kind, seed), True)))
    ours, theirs = _both(lambda L: _state(L.from_hif_dict(data)))
    if kind == "asc":
        # D55: the complex keeps the metadata; XGI drops it in SimplicialComplex(H)
        assert ours[0][1][5] == {"name": f"s{seed}"}
        assert theirs[0][1][5] == {}
        ours = ((ours[0][0], ours[0][1][:5] + ours[0][1][6:]), ours[1])
        theirs = ((theirs[0][0], theirs[0][1][:5] + theirs[0][1][6:]), theirs[1])
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kind", ["undirected", "directed"])
def test_hif_round_trips_through_both_libraries(kind, seed):
    """Each library reads the other's dict into the network it reads its own into."""
    ours = hr.from_hif_dict(json.loads(json.dumps(hr.to_hif_dict(_network(hr, kind, seed), True))))
    via_xgi = xgi_real.from_hif_dict(
        json.loads(json.dumps(hr.to_hif_dict(_network(hr, kind, seed), True)))
    )
    assert _state(ours)[1:] == _state(via_xgi)[1:]
    if kind == "undirected":
        H = _network(hr, kind, seed)
        # `convert_nans=True` writes each NaN, nested ones too, as None.
        expected = {n: _canonical(_nan_as_none(dict(H.nodes[n]))) for n in H.nodes}
        assert _state(ours)[2:4] == (_state(H)[2], expected)


def _nan_as_none(d):
    """XGI's `_replace_nan_with_none` (`to_hif_dict(H, convert_nans=True)`)."""
    out = {}
    for key, value in d.items():
        if isinstance(value, float) and math.isnan(value):
            out[key] = None
        elif isinstance(value, dict):
            out[key] = _nan_as_none(value)
        else:
            out[key] = value
    return out


@pytest.mark.parametrize(
    "nodetype,edgetype", [(str, None), (None, str), (float, float), (int, int), (None, None)]
)
def test_from_hif_dict_casts_ids_as_xgi(nodetype, edgetype):
    data = {
        "network-type": "undirected",
        "incidences": [{"edge": 0, "node": 1}, {"edge": "e", "node": "2"}, {"edge": 1, "node": 3}],
        "nodes": [{"node": "9", "attrs": {"a": 1}}],
        "edges": [{"edge": 5}],
    }
    ours, theirs = _both(lambda L: _state(L.from_hif_dict(data, nodetype, edgetype)))
    assert ours == theirs


def test_from_hif_dict_refusals():
    cases = [
        {"network-type": "undirected"},  # no incidences: KeyError
        {"incidences": [{"edge": 0}]},
        {"network-type": "directed", "incidences": [{"edge": 0, "node": 1}]},
    ]
    for data in cases:
        ours, theirs = _both(lambda L: L.from_hif_dict(data))
        assert ours == theirs
    # D63: XGI leaves its network unbound and fails with UnboundLocalError
    data = {"network-type": "hyper", "incidences": []}
    ours, theirs = _both(lambda L: L.from_hif_dict(data))
    assert theirs[0][:2] == ("err", "UnboundLocalError")
    assert ours[0] == (
        "err",
        "XGIError",
        "Unknown network-type 'hyper': it must be one of 'undirected', 'directed', 'asc'.",
    )


def _without_d55(kind, state):
    """D55: a complex read from HIF keeps its metadata; XGI's `SimplicialComplex(H)` drops it."""
    return state[:5] + state[6:] if kind == "asc" else state


@pytest.mark.parametrize("suffix", [".json", ".json.gz", ".json.bz2", ".json.xz"])
@pytest.mark.parametrize("kind", KINDS)
def test_write_and_read_hif_files(tmp_path, kind, suffix):
    """Each library writes the records the other writes (D61: in its own order), and reads either
    file into the network the other reads it into."""
    paths = {}
    for L in (hr, xgi_real):
        paths[L] = tmp_path / f"{L.__name__}{suffix}"
        L.write_hif(_network(L, kind, 3), paths[L])
    ours_file = json.loads(hr._hypergraph_rs_core._read_text(paths[hr]))
    theirs_file = json.loads(xgi_real.readwrite.hif.xopen(paths[xgi_real]).read())
    assert _hif_summary(ours_file) == _hif_summary(theirs_file)
    for path in paths.values():
        ours, theirs = _both(lambda L: _state(L.read_hif(path)))
        assert ours[1] == theirs[1] == []
        assert _without_d55(kind, ours[0][1]) == _without_d55(kind, theirs[0][1])


@pytest.mark.parametrize("container", ["list", "dict"])
def test_hif_collections(tmp_path, container):
    """The same files and collection record from both libraries; each library reads either
    collection into the networks the other reads it into."""
    written = {}
    for L in (hr, xgi_real):
        folder = tmp_path / L.__name__
        folder.mkdir()
        networks = [_network(L, kind, i) for i, kind in enumerate(KINDS)]
        if container == "dict":
            networks = dict(zip(["a", "b", "c"], networks))
        L.write_hif_collection(networks, folder, "coll")
        info = folder / "coll_collection_information.json"
        written[L] = (sorted(p.name for p in folder.iterdir()), json.loads(info.read_text()), info)
    assert written[hr][:2] == written[xgi_real][:2]
    names = list(written[hr][1]["datasets"])
    for _, _, info in written.values():
        ours, theirs = _both(lambda L: {k: _state(v) for k, v in L.read_hif_collection(info).items()})
        assert ours[1] == theirs[1] == []
        ours, theirs = ours[0][1], theirs[0][1]
        assert list(ours) == list(theirs) == names
        for name, kind in zip(names, KINDS):
            assert _without_d55(kind, ours[name]) == _without_d55(kind, theirs[name])


def test_read_hif_collection_refuses_a_bad_collection(tmp_path):
    path = tmp_path / "info.json"
    path.write_text(json.dumps({"type": "collection"}))
    ours, theirs = _both(lambda L: L.read_hif_collection(path))
    assert ours == theirs


def test_update_follows_xgi():
    def build(L):
        H = L.Hypergraph([[1, 2]])
        H.update(edges=[[2, 3], [4, 5]], nodes=[(9, {"c": 1}), 10])
        H.update(edges=[([4], {"w": 1})])
        H.update(edges=[], nodes=None)
        S = L.SimplicialComplex([[1, 2, 3]])
        S.update(nodes=[7])
        out = [_state(H), _state(S)]
        try:
            S.update(edges=[[1, 4]])
        except Exception as e:  # noqa: BLE001
            out.append((type(e).__name__, str(e)))
        out.append(_state(S))
        return out

    ours, theirs = _both(build)
    assert ours == theirs


IDXS = [5, 0, 7.0, 7.5, "x", "12", (1,), -3, True, np.int32(9), float("nan"), 10**20]


@pytest.mark.parametrize("idx", IDXS, ids=repr)
@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph", "SimplicialComplex"])
def test_update_uid_counter_follows_xgi(cls, idx):
    def build(L):
        N = getattr(L, cls)()
        if cls == "DiHypergraph":
            N.add_edge(([1], [2]))
        elif cls == "SimplicialComplex":
            N.add_simplex([1, 2])
        else:
            N.add_edge([1, 2])
        L.update_uid_counter(N, idx)
        return N._edge_uid

    ours, theirs = _both(build)
    if idx == 10**20:
        # the counter is a u64 in the library: ids past 2**64 - 1 do not exist
        assert theirs[0] == ("ok", 10**20 + 1)
        assert ours[0][:2] == ("err", "OverflowError")
        return
    assert ours == theirs


def test_update_uid_counter_refuses_what_xgi_refuses():
    ours, theirs = _both(lambda L: L.update_uid_counter(L.Hypergraph(), None))
    assert ours == theirs
    ours, theirs = _both(lambda L: L.update_uid_counter(object(), 3))
    assert ours == theirs


@pytest.mark.parametrize("p", [0, 1, 0.1, 0.3, 0.5, 0.9, 1e-3])
def test_geometric_draws_what_xgi_draws(p):
    def build(L):
        rng = np.random.default_rng(7)
        return [L.utils.geometric(p, rng) for _ in range(300)]

    ours, theirs = _both(build)
    assert ours == theirs


def test_geometric_is_exact_for_tiny_p():
    """D62: XGI's log(1 - p) is 0 below p = 1.1e-16, so it draws infinity."""
    draws = [hr.utils.geometric(1e-18, np.random.default_rng(i)) for i in range(50)]
    assert all(np.isfinite(d) and d >= 1 for d in draws)
    assert np.isinf(xgi_real.utils.geometric(1e-18, np.random.default_rng(0)))


@pytest.mark.parametrize("p", [-0.5, 1.5, float("nan")])
def test_geometric_refuses_a_p_outside_the_unit_interval(p):
    """D62: XGI returns 1 or a count below 1."""
    with pytest.raises(ValueError, match=r"p must be in \[0, 1\]"):
        hr.utils.geometric(p, np.random.default_rng(0))
    assert xgi_real.utils.geometric(p, np.random.default_rng(0)) < 2


def test_view_repr_and_str():
    def build(L):
        H = L.Hypergraph([[1, 2], [2, "a"], []])
        D = L.DiHypergraph([([1], [2]), ([], [3])])
        S = L.SimplicialComplex([[1, 2, 3]])
        views = [H.nodes, H.edges, D.nodes, D.edges, S.nodes, S.edges]
        views += [H.nodes.filterby("degree", 1), H.edges([0]), D.nodes.isolates(), H.edges.empty()]
        return [(repr(v), str(v)) for v in views]

    ours, theirs = _both(build)
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_dual_orders_nodes_as_xgi(seed):
    def build(L):
        r = random.Random(seed)
        H = L.Hypergraph()
        H.add_nodes_from(range(r.randint(3, 9)))
        for i in range(r.randint(1, 6)):
            H.add_edge(r.sample(range(9), r.randint(0, 4)), w=i)
        for _ in range(r.randint(0, 3)):
            H.add_node_to_edge(r.randrange(H.num_edges), r.randrange(12))
        D = H.dual()
        return _state(D)[:6], _state(D.dual())[1:5], D._edge_uid, list(D.edges)

    ours, theirs = _both(build)
    assert ours[1] == theirs[1]
    assert ours[0][1][:2] == theirs[0][1][:2]
    # D64: past the largest integer edge id in the library; XGI's `add_edges_from` advances its
    # counter only from the last id it adds, so a later `add_edge` can reuse an id
    edges = ours[0][1][3]
    assert ours[0][1][2] == max(edges, default=-1) + 1
    assert theirs[0][1][2] == (edges[-1] + 1 if edges else 0)


EDGE_IDS = [5, "5", "+5", "05", 7.0, 7.5, True, False, np.int32(9), np.int64(4), np.float64(3.0),
            -3, (1, 2), "x", 2**63 + 5, float("nan")]
ADDS = {
    "add_edge": lambda L, idx: L.Hypergraph().add_edge([1], idx=idx),
    "add_edges_from": lambda L, idx: L.Hypergraph().add_edges_from([([1], idx)]),
    "add_node_to_edge": lambda L, idx: L.Hypergraph().add_node_to_edge(idx, 1),
    "DiHypergraph.add_edge": lambda L, idx: L.DiHypergraph().add_edge(([1], [2]), idx=idx),
}


@pytest.mark.parametrize("idx", EDGE_IDS, ids=repr)
@pytest.mark.parametrize("add", list(ADDS))
def test_automatic_edge_ids_follow_xgi(add, idx):
    """An edge id advances the counter as XGI's `update_uid_counter` does: an id equal to an
    integer does (a bool, a NumPy integer, an integral float), a `str` never does, and the
    automatic ids after it are XGI's. Before 0.4.0 a NumPy integer or a bool hid the automatic id
    equal to it."""

    def build(L):
        if add.startswith("Di"):
            N = L.DiHypergraph()
            N.add_edge(([1], [2]), idx=idx)
            u = N._edge_uid
            N.add_edge(([3], [4]))
            N.add_edge(([5], [6]))
        else:
            N = L.Hypergraph()
            getattr(N, add)(*(([1], idx) if add == "add_edge" else ([([1], idx)],) if add ==
                              "add_edges_from" else (idx, 1)))
            u = N._edge_uid
            N.add_edge([3])
            N.add_edge([4])
        return u, list(N.edges), N.num_edges, _state(N)[2]

    ours, theirs = _both(build)
    assert ours == theirs


@pytest.mark.parametrize("edgetype", [None, int, str])
@pytest.mark.parametrize("nodetype", [None, int])
def test_read_bipartite_edgelist_ids_follow_xgi(tmp_path, nodetype, edgetype):
    """The reader builds what XGI builds from the cast ids: file ids cast to one id ("1" and "01"
    through `int`) are one node or one edge, and a `str` edge id leaves the counter alone."""
    path = tmp_path / "b.txt"
    path.write_text("1 0\n01 0\n2 00\n3 0\n4 7\n")

    def build(L):
        H = L.read_bipartite_edgelist(path, nodetype=nodetype, edgetype=edgetype)
        u = H._edge_uid
        H.add_edge([9])
        return u, _state(H)

    ours, theirs = _both(build)
    assert ours == theirs


@pytest.mark.parametrize("nodetype", [None, int, float])
def test_read_edgelist_ids_follow_xgi(tmp_path, nodetype):
    path = tmp_path / "e.txt"
    path.write_text("1 2\n01 3\n2.0 4\n")

    def build(L):
        H = L.read_edgelist(path, nodetype=nodetype)
        return _state(H)

    ours, theirs = _both(build)
    assert ours == theirs


MISSING = [77, "zz", (1, 2)]
CALLS = {
    "H.nodes[x]": lambda L, H, D, S, x: H.nodes[x],
    "H.edges[x]": lambda L, H, D, S, x: H.edges[x],
    "H.nodes.memberships(x)": lambda L, H, D, S, x: H.nodes.memberships(x),
    "H.edges.members(x)": lambda L, H, D, S, x: H.edges.members(x),
    "H.remove_node(x)": lambda L, H, D, S, x: H.remove_node(x),
    "H.remove_edge(x)": lambda L, H, D, S, x: H.remove_edge(x),
    "H.remove_edges_from([x])": lambda L, H, D, S, x: H.remove_edges_from([x]),
    "H.remove_nodes_from([x])": lambda L, H, D, S, x: H.remove_nodes_from([x]),
    "H.remove_node_from_edge(0, x)": lambda L, H, D, S, x: H.remove_node_from_edge(0, x),
    "H.remove_node_from_edge(x, 1)": lambda L, H, D, S, x: H.remove_node_from_edge(x, 1),
    "H.remove_node_from_edge(1, 1)": lambda L, H, D, S, x: H.remove_node_from_edge(1, 1),
    "H.nodes.neighbors(x)": lambda L, H, D, S, x: H.nodes.neighbors(x),
    "H.edges.neighbors(x)": lambda L, H, D, S, x: H.edges.neighbors(x),
    "H.nodes.degree[x]": lambda L, H, D, S, x: H.nodes.degree[x],
    "H.double_edge_swap(1, x, 0, 1)": lambda L, H, D, S, x: H.double_edge_swap(1, x, 0, 1),
    "H.double_edge_swap(1, 3, x, 1)": lambda L, H, D, S, x: H.double_edge_swap(1, 3, x, 1),
    "H.double_edge_swap(4, 3, 0, 1)": lambda L, H, D, S, x: H.double_edge_swap(4, 3, 0, 1),
    "H.nodes([1, x])": lambda L, H, D, S, x: list(H.nodes([1, x])),
    "H.edges([x, 0, 'q'])": lambda L, H, D, S, x: list(H.edges([x, 0, "q"])),
    "edge_neighborhood(H, x)": lambda L, H, D, S, x: L.edge_neighborhood(H, x),
    "D.nodes[x]": lambda L, H, D, S, x: D.nodes[x],
    "D.edges[x]": lambda L, H, D, S, x: D.edges[x],
    "D.nodes.memberships(x)": lambda L, H, D, S, x: D.nodes.memberships(x),
    "D.nodes.dimemberships(x)": lambda L, H, D, S, x: D.nodes.dimemberships(x),
    "D.edges.members(x)": lambda L, H, D, S, x: D.edges.members(x),
    "D.edges.dimembers(x)": lambda L, H, D, S, x: D.edges.dimembers(x),
    "D.edges.head(x)": lambda L, H, D, S, x: D.edges.head(x),
    "D.edges.tail(x)": lambda L, H, D, S, x: D.edges.tail(x),
    "D.remove_node(x)": lambda L, H, D, S, x: D.remove_node(x),
    "D.remove_edge(x)": lambda L, H, D, S, x: D.remove_edge(x),
    "D.remove_nodes_from([x])": lambda L, H, D, S, x: D.remove_nodes_from([x]),
    "D.remove_node_from_edge(0, x, 'in')": lambda L, H, D, S, x: D.remove_node_from_edge(0, x, "in"),
    "D.remove_node_from_edge(0, 2, 'in')": lambda L, H, D, S, x: D.remove_node_from_edge(0, 2, "in"),
    "D.nodes([x])": lambda L, H, D, S, x: list(D.nodes([x])),
    "D.edges([x])": lambda L, H, D, S, x: list(D.edges([x])),
    "S.remove_simplex_id(x)": lambda L, H, D, S, x: S.remove_simplex_id(x),
    "S.remove_node(x)": lambda L, H, D, S, x: S.remove_node(x),
    "S.edges.members(x)": lambda L, H, D, S, x: S.edges.members(x),
}


@pytest.mark.parametrize("x", MISSING, ids=repr)
@pytest.mark.parametrize("call", list(CALLS))
def test_a_missing_id_raises_xgis_error(call, x):
    def build(L):
        H = L.Hypergraph([[1, 2, 3], [3, 4]])
        D = L.DiHypergraph([([1], [2])])
        S = L.SimplicialComplex([[1, 2]])
        return CALLS[call](L, H, D, S, x)

    ours, theirs = _both(build)
    assert ours == theirs
