"""Differential test of XGI's `convert` module, the class constructors, `empty_dihypergraph`,
`empty_simplicial_complex` and the views' Mapping and Set methods against the real XGI 1.1 (the
test-only oracle).

Random hypergraphs, simplicial complexes and directed hypergraphs, with integer and string ids,
attributes and isolated nodes, go through both libraries. Registered divergences are compared as
the register says:

- D5: `to_bipartite_pandas_dataframe` lists each node's edges in the network's edge order, XGI in
  set order, so rows are compared as a multiset and the library's order is checked on its own.
- D47: `from_incidence_matrix` reads the matrix in index order, a row of zeros is a node and a
  zero entry (stored or not) is no incidence.
- D55: `to_simplicial_complex(H)` keeps a hypergraph's network attributes.
- D64: every integer edge id advances the edge counter, so a dict of edges with the ids
  `"e", 7, "f"` leaves it at 8; XGI's `add_edges_from` reads only the last id, and leaves it at 0.
- D66: each `to_*` function returns the network it fills; XGI returns None for some inputs, so
  XGI's network is read from the `create_using` instance it filled.
- D67: a `SimplicialComplex` filled from a DataFrame keeps the edge column's ids.
- D68: `to_dihypergraph` reads a list or a dict into a `DiHypergraph`.
- D69: `max_edge_order` and `cut_to_order` count a directed edge's tail and head together.

The views' sets of string ids iterate in XGI's order under every `PYTHONHASHSEED` (XGI hands out a
copy of the stored set, and so does the library), so the face ids of a complex made from a
hypergraph are compared exactly.
"""

import collections.abc
import random
import subprocess
import sys
import warnings

import numpy as np
import pytest
import scipy.sparse as sp

xgi_real = pytest.importorskip("xgi")
pd = pytest.importorskip("pandas")
nx = pytest.importorskip("networkx")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(12)
KINDS = ["undirected", "asc", "directed"]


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


def _is_directed(N):
    return isinstance(N, (hr.DiHypergraph, xgi_real.DiHypergraph))


def _state(N):
    """A network as data: class, nodes in order, members, attributes, network attributes and the
    edge counter."""
    members = N.edges.dimembers(dtype=dict) if _is_directed(N) else N.edges.members(dtype=dict)
    return (
        type(N).__name__,
        list(N.nodes),
        members,
        list(N.edges),
        {n: dict(N.nodes[n]) for n in N.nodes},
        {e: dict(N.edges[e]) for e in N.edges},
        dict(N._net_attr),
        N._edge_uid,
    )


def _counter_apart(ours, theirs, data):
    """D64 for the dict input `{"e": ..., 7: ..., "f": ...}` read into a Hypergraph: the
    library's counter is past 7, XGI's is where the last id, a str, left it. (A complex numbers
    its faces from the counter, which `add_simplices_from` moves past every id in both.) The
    rest is compared as it is."""
    if data != "dict" or ours[0][0] != "ok" or ours[0][1][0] != "Hypergraph":
        return ours, theirs
    assert ours[0][1][7] == 8
    assert theirs[0][1][7] in (0, 1)  # 1 where create_using held an edge before it was cleared
    return (
        ((ours[0][0], ours[0][1][:7]), ours[1]),
        ((theirs[0][0], theirs[0][1][:7]), theirs[1]),
    )


def _unordered(state):
    """`_state` without the order of the nodes and the edges (D47, D67)."""
    name, nodes, members, edges, *rest = state
    return (name, set(nodes), members, set(edges), *rest)


def _ids(rng, n, prefix):
    if rng.random() < 0.5:
        return list(range(n))
    return [f"{prefix}{i}" for i in range(n)]


def _attr(rng, i):
    """Attributes of several Python types: the library keeps the objects, as XGI does. No NaN,
    which the comparisons here would find unequal to itself."""
    roll = rng.random()
    if roll < 0.4:
        return {}
    if roll < 0.6:
        return {"w": i, "c": f"x{i}"}
    if roll < 0.8:
        return {"t": (i, "t"), "s": {i}, "f": frozenset({i})}
    return {"w": i / 4, "nested": {"k": i}}


def _network(L, kind, seed):
    rng = random.Random(seed)
    nodes = _ids(rng, rng.randint(4, 8), "n")
    if kind == "directed":
        N = L.DiHypergraph(name=f"d{seed}")
        for i in range(rng.randint(1, 5)):
            tail = rng.sample(nodes, rng.randint(1, 3))
            head = rng.sample(nodes, rng.randint(1, 3))
            N.add_edge((tail, head), **_attr(rng, i))
    elif kind == "asc":
        N = L.SimplicialComplex(name=f"s{seed}")
        N.add_simplices_from([rng.sample(nodes, rng.randint(2, 4)) for _ in range(rng.randint(1, 3))])
        N.set_edge_attributes({e: _attr(rng, i) for i, e in enumerate(N.edges)})
    else:
        N = L.Hypergraph(name=f"h{seed}", x=seed)
        for i in range(rng.randint(2, 6)):
            members = rng.sample(nodes, rng.randint(1, min(5, len(nodes))))
            N.add_edge(members, **_attr(rng, i))
        # a nested edge for the encapsulation DAG
        first = list(N.edges.members(list(N.edges)[0]))
        if len(first) > 1:
            N.add_edge(first[:-1])
    N.add_node("lonely", c=1)
    N.set_node_attributes({list(N.nodes)[0]: _attr(rng, 9) or {"a": 0}})
    return N


# ---------------------------------------------------------------------------------------------
# The views: XGI's IDView is a Mapping and a Set
# ---------------------------------------------------------------------------------------------


def _view_ops(N, which):
    V = getattr(N, which)
    ids = list(V)
    half = ids[::2]
    out = {
        "mapping": isinstance(V, collections.abc.Mapping),
        "set": isinstance(V, collections.abc.Set),
        "keys": list(V.keys()),
        "items": [(k, dict(v)) for k, v in V.items()],
        "values": [dict(v) for v in V.values()],
        "get": [dict(V.get(i)) for i in ids],
        "get-missing": V.get("zz-missing"),
        "get-default": V.get("zz-missing", 5),
        "eq-dict": V == {i: dict(V[i]) for i in ids},
        "eq-wrong-attrs": V == {i: {"zz": 1} for i in ids},
        "eq-list": V == ids,
        "ne-dict": V != {i: dict(V[i]) for i in ids},
        "isdisjoint": (V.isdisjoint(half), V.isdisjoint(["zz-missing"])),
        "le": (V <= set(ids), V <= set(half), V < set(ids) | {"zz"}, V < set(ids)),
        "ge": (V >= set(half), V >= set(ids) | {"zz"}, V > set(half), V > set(ids)),
    }
    for name, op in [
        ("and", lambda: V & half),
        ("rand", lambda: half & V),
        ("sub", lambda: V - half),
        ("or", lambda: V | half),
        ("ror", lambda: half | V),
        ("xor-self", lambda: V ^ half),
        ("or-foreign", lambda: V | ["zz-missing"]),
        ("rsub-foreign", lambda: ["zz-missing"] - V),
        ("xor-foreign", lambda: V ^ ["zz-missing"]),
    ]:
        try:
            r = op()
            out[name] = (type(r).__name__, list(r))
        except Exception as e:  # noqa: BLE001 - the exception is what is compared
            out[name] = (type(e).__name__, str(e))
    try:
        hash(V)
        out["hash"] = "hashable"
    except TypeError:
        out["hash"] = "TypeError"
    return out


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("which", ["nodes", "edges"])
@pytest.mark.parametrize("kind", KINDS)
def test_views_are_xgis_mappings_and_sets(kind, which, seed):
    ours, theirs = _both(lambda L: _view_ops(_network(L, kind, seed), which))
    assert ours == theirs


BIG = ["n3", "n4", "n2", "n1", "n0", "n7", "n9", "n5"]  # past 5 members a set's table grows


@pytest.mark.parametrize("build", ["constructor", "add_edge", "add_edges_from", "dict", "add_node_to_edge"])
def test_view_sets_iterate_as_xgis(build):
    """XGI's views hand out a copy of the stored set, whose iteration order for string ids can
    differ from the stored set's; the library's views do the same, so both iterate alike under
    any PYTHONHASHSEED, and a complex made from the hypergraph numbers its faces alike."""

    def run(L):
        if build == "constructor":
            H = L.Hypergraph([BIG, BIG[2:], BIG[:6]])
        else:
            H = L.Hypergraph()
            for i, e in enumerate([BIG, BIG[2:], BIG[:6]]):
                if build == "add_edge":
                    H.add_edge(e)
                elif build == "add_edges_from":
                    H.add_edges_from([e])
                elif build == "dict":
                    H.add_edges_from({i: e})
                else:
                    for n in e:
                        H.add_node_to_edge(i, n)
        return (
            [list(m) for m in H.edges.members()],
            [list(m) for m in H.nodes.memberships(dtype=list)],
            _state(L.SimplicialComplex(H)),
            _state(L.to_simplicial_complex(H)),
        )

    ours, theirs = _both(run)
    assert ours == theirs


# ---------------------------------------------------------------------------------------------
# to_hypergraph, to_dihypergraph, to_simplicial_complex and the constructors
# ---------------------------------------------------------------------------------------------

DF_ROWS = [[1, "a"], [2, "a"], [2, "b"], [3, "b"], [4, "c"], [1, "c"], [3, "c"]]
MATRIX = [[1, 0, 1], [1, 1, 0], [0, 1, 1], [0, 0, 1]]  # no row of zeros: XGI reads every node

INPUTS = {
    "none": lambda L: None,
    "hypergraph": lambda L: _network(L, "undirected", 3),
    "complex": lambda L: _network(L, "asc", 4),
    "directed": lambda L: _network(L, "directed", 5),
    "list": lambda L: [[1, 2, 3], [2, 4], ["a", 1]],
    "dict": lambda L: {"e": [1, 2], 7: [2, 3, 4], "f": ["x"]},
    "dilist": lambda L: [([1, 2], [3]), ([3], ["a", "b"])],
    "didict": lambda L: {"e": ([1], [2, 3]), 4: (["a"], [1])},
    "dataframe": lambda L: pd.DataFrame(DF_ROWS),
    "dense": lambda L: np.array(MATRIX),
    "csr": lambda L: sp.csr_array(MATRIX),
    "int": lambda L: 1,
    "tuple": lambda L: ((1, 2), (2, 3)),
    "str": lambda L: "abc",
}

FUNCTIONS = {
    "to_hypergraph": (
        "Hypergraph",
        ["none", "hypergraph", "complex", "directed", "list", "dict", "dataframe", "dense", "csr",
         "int", "tuple", "str"],
    ),
    "to_dihypergraph": (
        "DiHypergraph",
        ["none", "directed", "dilist", "didict", "hypergraph", "complex", "dataframe", "dense",
         "int", "tuple"],
    ),
    "to_simplicial_complex": (
        "SimplicialComplex",
        ["none", "complex", "hypergraph", "list", "dict", "dataframe", "dense", "csr", "directed",
         "int", "tuple"],
    ),
}
CASES = [(f, i) for f, (_, inputs) in FUNCTIONS.items() for i in inputs]


def _target(L, function):
    return getattr(L, FUNCTIONS[function][0])


def _create_using(L, function, how):
    if how == "none":
        return None
    cls = _target(L, function)
    if how == "class":
        return cls
    # an instance that holds something, so that clearing it shows
    N = cls()
    N.add_node("old")
    N["old"] = True
    return N


def _convert(L, function, data, how):
    """What `function(data, create_using)` fills: its return value, or, where XGI returns None
    (D66), the instance it filled, or else the network it fills when handed an instance."""
    cu = _create_using(L, function, how)
    result = getattr(L, function)(data, cu)
    if result is None:
        assert L is xgi_real, "D66: the library returns what it fills"
        if cu is None or isinstance(cu, type):
            cu = _target(L, function)()
            assert getattr(L, function)(data, cu) is None
        result = cu
    return _state(result)


@pytest.mark.parametrize("how", ["none", "class", "instance"])
@pytest.mark.parametrize("function,data", CASES)
def test_to_functions_build_what_xgi_builds(function, data, how):
    ours, theirs = _both(lambda L: _convert(L, function, INPUTS[data](L), how))
    ours, theirs = _counter_apart(ours, theirs, data)
    if data in ("dense", "csr") and ours[0][0] == "ok":
        # D47: the matrix in index order; this matrix has no row of zeros and no stored zero, so
        # the networks hold the same nodes and edges
        ours = ((ours[0][0], _unordered(ours[0][1])), ours[1])
        theirs = ((theirs[0][0], _unordered(theirs[0][1])), theirs[1])
    if function == "to_simplicial_complex" and data == "hypergraph":
        # D55: the complex keeps the hypergraph's network attributes; XGI leaves them behind
        assert ours[0][1][6] == {"name": "h3", "x": 3}
        assert theirs[0][1][6] == {}
        ours = ((ours[0][0], ours[0][1][:6] + ours[0][1][7:]), ours[1])
        theirs = ((theirs[0][0], theirs[0][1][:6] + theirs[0][1][7:]), theirs[1])
    if function == "to_simplicial_complex" and data == "dataframe" and how != "none":
        # D67: the simplices keep the edge column's ids; XGI numbers them from 0
        assert [e for e in ours[0][1][3] if isinstance(e, str)] == ["a", "b", "c"]
        assert [e for e in theirs[0][1][3] if isinstance(e, str)] == []
        ours_members = sorted(map(sorted, ours[0][1][2].values()))
        theirs_members = sorted(map(sorted, theirs[0][1][2].values()))
        assert ours_members == theirs_members
        return
    if function == "to_dihypergraph" and data in ("dilist", "didict") and how == "none":
        # D68: a DiHypergraph, as with a DiHypergraph class or instance; XGI reads the pairs into
        # an undirected Hypergraph and fails or builds one
        expected = _both(lambda L: _convert(L, function, INPUTS[data](L), "class"))
        assert ours == expected[0] == expected[1]
        assert theirs[0][0] == "err" or theirs[0][1][0] == "Hypergraph"
        return
    assert ours == theirs


CONSTRUCTOR_INPUTS = {
    "Hypergraph": FUNCTIONS["to_hypergraph"][1][1:],
    "DiHypergraph": FUNCTIONS["to_dihypergraph"][1][1:],
    "SimplicialComplex": FUNCTIONS["to_simplicial_complex"][1][1:],
}


@pytest.mark.parametrize(
    "cls,data", [(c, i) for c, inputs in CONSTRUCTOR_INPUTS.items() for i in inputs]
)
def test_constructors_build_what_xgi_builds(cls, data):
    """`cls(data, **attr)`: XGI's `__init__` hands `data` to the `to_*` function with
    `create_using=self`, then sets the keyword attributes."""
    ours, theirs = _both(lambda L: _state(getattr(L, cls)(INPUTS[data](L), kw=1)))
    ours, theirs = _counter_apart(ours, theirs, data)
    if data in ("dense", "csr") and ours[0][0] == "ok":
        ours = ((ours[0][0], _unordered(ours[0][1])), ours[1])  # D47
        theirs = ((theirs[0][0], _unordered(theirs[0][1])), theirs[1])
    if cls == "SimplicialComplex" and data == "hypergraph":
        assert ours[0][1][6] == {"name": "h3", "x": 3, "kw": 1}  # D55
        assert theirs[0][1][6] == {"kw": 1}
        return
    if cls == "SimplicialComplex" and data == "dataframe":
        assert ours[0][1][3][:3] == ["a", "b", "c"]  # D67
        assert theirs[0][1][3][:3] == [0, 1, 2]
        return
    assert ours == theirs


def test_the_constructors_read_a_directed_hypergraph_as_xgi():
    """`Hypergraph(D)`: each directed edge is the union of its tail and its head, and the
    network attributes come along."""
    for seed in SEEDS:
        ours, theirs = _both(lambda L: _state(L.Hypergraph(_network(L, "directed", seed))))
        assert ours == theirs
        assert ours[0][1][6] == {"name": f"d{seed}"}


# ---------------------------------------------------------------------------------------------
# The incidence matrix (D47)
# ---------------------------------------------------------------------------------------------

FORMATS = [
    np.array, np.asmatrix, sp.csr_array, sp.csc_array, sp.coo_array, sp.lil_array,
    sp.csr_matrix, sp.csc_matrix, sp.coo_matrix, sp.lil_matrix,
]


def _random_matrix(seed, zero_rows):
    rng = np.random.default_rng(seed)
    n, m = int(rng.integers(2, 7)), int(rng.integers(1, 6))
    M = (rng.random((n, m)) < 0.45).astype(int)
    M[rng.integers(n), :] = 0 if zero_rows else M[rng.integers(n), :]
    for j in range(m):  # no column of zeros: a network holds no empty edge
        if not M[:, j].any():
            M[rng.integers(n), j] = 1
    if not zero_rows:
        for i in range(n):
            if not M[i].any():
                M[i, rng.integers(m)] = 1
    return M


# np.asmatrix itself warns that numpy.matrix is not recommended; XGI reads one all the same
pytestmark = pytest.mark.filterwarnings("ignore:the matrix subclass:PendingDeprecationWarning")


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("fmt", FORMATS, ids=lambda f: f.__name__)
def test_from_incidence_matrix_holds_xgis_incidences(fmt, seed):
    M = _random_matrix(seed, zero_rows=False)
    ours, theirs = _both(lambda L: _unordered(_state(L.from_incidence_matrix(fmt(M)))))
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("fmt", FORMATS, ids=lambda f: f.__name__)
def test_from_incidence_matrix_reads_the_matrix_in_index_order(fmt, seed):
    """D47: row i is node i and column j is edge j, a row of zeros is an isolated node, and the
    result is the same network whatever the storage format."""
    M = _random_matrix(seed, zero_rows=True)
    n, m = M.shape
    H = hr.from_incidence_matrix(fmt(M))
    assert list(H.nodes) == list(range(n))
    assert list(H.edges) == list(range(m))
    assert H.edges.members(dtype=dict) == {j: set(np.flatnonzero(M[:, j])) for j in range(m)}
    assert _state(H) == _state(hr.from_incidence_matrix(M))
    # the inverse of incidence_matrix
    assert (hr.incidence_matrix(H, sparse=False) == M).all()
    # XGI drops the row of zeros
    X = xgi_real.from_incidence_matrix(fmt(M))
    assert set(X.nodes) == {i for i in range(n) if M[i].any()}


def test_from_incidence_matrix_counts_only_nonzero_values():
    """D47: a stored zero, and duplicate entries that sum to zero, are no incidence; XGI walks the
    stored entries and counts both."""
    stored_zero = sp.csr_array(
        (np.array([1, 0, 1, 1]), (np.array([0, 1, 1, 2]), np.array([0, 0, 1, 1]))), shape=(3, 2)
    )
    assert stored_zero.nnz == 4
    cancelling = sp.coo_array(
        (np.array([1, -1, 1, 1]), (np.array([0, 0, 1, 2]), np.array([0, 0, 0, 1]))), shape=(3, 2)
    )
    for I, ours_members, xgi_members in [
        (stored_zero, {0: {0}, 1: {1, 2}}, {0: {0, 1}, 1: {1, 2}}),
        (cancelling, {0: {1}, 1: {2}}, {0: {0, 1}, 1: {2}}),
    ]:
        assert hr.from_incidence_matrix(I).edges.members(dtype=dict) == ours_members
        assert xgi_real.from_incidence_matrix(I).edges.members(dtype=dict) == xgi_members
    # the input is left as it was
    assert stored_zero.nnz == 4
    csc = sp.csc_array(stored_zero)
    hr.from_incidence_matrix(csc)
    assert csc.nnz == 4


def test_from_incidence_matrix_takes_weights_and_booleans():
    W = np.array([[0.5, 0.0], [2.0, -1.0], [0.0, 0.25]])
    expected = {0: {0, 1}, 1: {1, 2}}
    for I in (W, W != 0, sp.csr_array(W)):
        assert hr.from_incidence_matrix(I).edges.members(dtype=dict) == expected


LABELS = {
    "none": (None, None),
    "lists": (["a", "b", "c", "d"], [10, 20, 30]),
    "arrays": (np.array(["a", "b", "c", "d"]), np.array([10, 20, 30])),
    "shared-edge-label": (None, ["e", "e", "f"]),
    "short-nodes": (["a", "b"], None),
    "short-edges": (None, [1]),
}


@pytest.mark.parametrize("labels", list(LABELS))
def test_from_incidence_matrix_labels_follow_xgi(labels):
    nodelabels, edgelabels = LABELS[labels]
    ours, theirs = _both(
        lambda L: _unordered(_state(L.from_incidence_matrix(np.array(MATRIX), None, nodelabels, edgelabels)))
    )
    assert ours == theirs


@pytest.mark.parametrize("how", ["class", "instance", "complex"])
def test_from_incidence_matrix_create_using_follows_xgi(how):
    def build(L):
        cu = {
            "class": L.Hypergraph,
            "instance": L.Hypergraph([["old", 1]], name="old"),
            "complex": L.SimplicialComplex,
        }[how]
        return _unordered(_state(L.from_incidence_matrix(np.array(MATRIX), cu)))

    ours, theirs = _both(build)
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kind", ["undirected", "asc"])
@pytest.mark.parametrize("sparse", [True, False])
@pytest.mark.parametrize("index", [True, False])
def test_to_incidence_matrix_follows_xgi(kind, seed, sparse, index):
    def build(L):
        r = L.to_incidence_matrix(_network(L, kind, seed), sparse, index)
        I, extra = (r[0], r[1:]) if index else (r, None)
        dense = I.toarray() if hasattr(I, "toarray") else np.asarray(I)
        return sp.issparse(I), dense.tolist(), extra

    ours, theirs = _both(build)
    assert ours == theirs


# ---------------------------------------------------------------------------------------------
# The line graph and the encapsulation DAG
# ---------------------------------------------------------------------------------------------


def _graph(G):
    return (
        type(G).__name__,
        list(G.nodes(data=True)),
        list(G.edges(data=True)),
    )


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("s", [-1, 0, 1, 2, 3])
@pytest.mark.parametrize("weights", [None, "absolute", "normalized"])
def test_to_line_graph_follows_xgi(seed, s, weights):
    ours, theirs = _both(lambda L: _graph(L.to_line_graph(_network(L, "undirected", seed), s, weights)))
    assert ours == theirs


def test_to_line_graph_refuses_what_xgi_refuses():
    ours, theirs = _both(lambda L: L.to_line_graph(_network(L, "undirected", 0), 1, "relative"))
    assert ours == theirs
    assert ours[0][0] == "err"


def _dag(G):
    return (
        type(G).__name__,
        list(G.nodes),
        sorted(G.edges, key=repr),
        {n: sorted(G.successors(n), key=repr) for n in G.nodes},
    )


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("subset_types", ["all", "immediate", "empirical", "neither"])
def test_to_encapsulation_dag_follows_xgi(seed, subset_types):
    ours, theirs = _both(
        lambda L: _dag(L.to_encapsulation_dag(_network(L, "undirected", seed), subset_types))
    )
    assert ours == theirs


def test_the_encapsulation_dag_of_xgis_example():
    """The example of XGI's docstring."""
    edges = [["a", "b", "c"], ["b", "c", "f"], ["a", "b"], ["c", "e"], ["a"], ["f"]]
    for subset_types, expected in [
        ("all", [(0, 2), (0, 4), (2, 4), (1, 5)]),
        ("immediate", [(0, 2), (2, 4)]),
        ("empirical", [(0, 2), (2, 4), (1, 5)]),
    ]:
        dag = hr.to_encapsulation_dag(hr.Hypergraph(edges), subset_types)
        assert list(dag.edges()) == expected


@pytest.mark.parametrize("seed", SEEDS)
def test_empirical_subsets_filter_follows_xgi(seed):
    def build(L):
        H = _network(L, "undirected", seed)
        dag = L.to_encapsulation_dag(H, "all")
        assert L.empirical_subsets_filter(H, dag) is dag
        return _dag(dag)

    ours, theirs = _both(build)
    assert ours == theirs


# ---------------------------------------------------------------------------------------------
# Simplices, skeletons and cut_to_order
# ---------------------------------------------------------------------------------------------

SIMPLEX_DICTS = [
    {"a": [1, 2, 3], "b": [3, 4]},
    {0: [1, 2, 3], 1: [4, 5]},  # explicit ids that the faces' counter reaches
    {5: ["x", "y"], "z": ["x"]},
    {},
]


@pytest.mark.parametrize("d", SIMPLEX_DICTS, ids=repr)
@pytest.mark.parametrize("how", ["none", "class", "instance"])
def test_from_simplex_dict_follows_xgi(d, how):
    def build(L):
        cu = {"none": None, "class": L.SimplicialComplex, "instance": L.SimplicialComplex([[8, 9]])}[how]
        return _state(L.from_simplex_dict(d, cu))

    ours, theirs = _both(build)
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_from_max_simplices_follows_xgi(seed):
    ours, theirs = _both(lambda L: _state(L.from_max_simplices(_network(L, "asc", seed))))
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("order", [-1, 0, 1, 2, 3, 4])
@pytest.mark.parametrize("kind", ["undirected", "asc"])
def test_cut_to_order_and_k_skeleton_follow_xgi(kind, seed, order):
    ours, theirs = _both(lambda L: _state(L.cut_to_order(_network(L, kind, seed), order)))
    assert ours == theirs
    if kind == "asc":
        ours, theirs = _both(lambda L: _state(L.k_skeleton(_network(L, kind, seed), order)))
        assert ours == theirs


def test_cut_to_order_cuts_a_directed_hypergraph():
    """D69: XGI reads each directed edge's {in, out} record as a two-member edge, so
    `max_edge_order` is 1 whatever the edges, and `cut_to_order(D, 1)` keeps an edge of order 2.
    The library counts the edge's nodes, as `D.edges.order` does."""
    edges = [([1], [2, 3]), ([1], [2])]
    D = hr.DiHypergraph(edges)
    assert hr.max_edge_order(D) == 2
    assert hr.cut_to_order(D, 1).edges.dimembers(dtype=dict) == {1: ({1}, {2})}
    X = xgi_real.DiHypergraph(edges)
    assert X.edges.order.asdict() == {0: 2, 1: 1}
    assert xgi_real.max_edge_order(X) == 1
    assert list(xgi_real.cut_to_order(X, 1).edges) == [0, 1]


@pytest.mark.parametrize(
    "call",
    [
        lambda L: L.k_skeleton(L.Hypergraph([[1, 2, 3]]), 1),
        lambda L: L.from_max_simplices(L.Hypergraph([[1, 2, 3]])),
        lambda L: L.cut_to_order(L.Hypergraph(), 0),
    ],
)
def test_simplex_refusals_follow_xgi(call):
    ours, theirs = _both(call)
    assert ours == theirs
    assert ours[0][0] == "err"


# ---------------------------------------------------------------------------------------------
# The pandas pair
# ---------------------------------------------------------------------------------------------

COLUMNS = [(0, 1), ("n", "e"), (1, 0), ("e", "n"), (5, 1), ("q", "e"), (0, "e")]


@pytest.mark.parametrize("columns", COLUMNS, ids=repr)
@pytest.mark.parametrize("how", ["none", "instance", "complex"])
def test_from_bipartite_pandas_dataframe_follows_xgi(columns, how):
    df = pd.DataFrame(DF_ROWS + [[2, "a"]], columns=["n", "e"])

    def build(L):
        cu = {"none": None, "instance": L.Hypergraph([[8, 9]]), "complex": L.SimplicialComplex}[how]
        return _state(L.from_bipartite_pandas_dataframe(df, cu, *columns))

    ours, theirs = _both(build)
    if how == "complex" and ours[0][0] == "ok":
        # D67: the simplices keep the edge column's ids, so the complex is the one XGI builds from
        # the dict of edge id to members (from_simplex_dict)
        node_col, edge_col = (c if isinstance(c, str) else df.columns[c] for c in columns)
        simplices = {}
        for node, edge in zip(df[node_col], df[edge_col]):
            simplices.setdefault(edge, [])
            if node not in simplices[edge]:
                simplices[edge].append(node)
        expected = _state(xgi_real.from_simplex_dict(simplices))
        assert ours[0][1][1:] == expected[1:]
        assert sorted(map(sorted, ours[0][1][2].values()), key=repr) == sorted(
            map(sorted, theirs[0][1][2].values()), key=repr
        )
        return
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kind", ["undirected", "asc"])
def test_to_bipartite_pandas_dataframe_follows_xgi(kind, seed):
    def build(L):
        df = L.to_bipartite_pandas_dataframe(_network(L, kind, seed))
        return list(df.columns), sorted(map(repr, df.values.tolist())), df.dtypes.tolist()

    ours, theirs = _both(build)
    assert ours == theirs
    # D5: node by node, each node's edges in the network's edge order
    H = _network(hr, kind, seed)
    rows = hr.to_bipartite_pandas_dataframe(H).values.tolist()
    edges = list(H.edges)
    assert rows == [
        [n, e] for n in H.nodes for e in sorted(H.nodes.memberships(n), key=edges.index)
    ]


# ---------------------------------------------------------------------------------------------
# empty_dihypergraph and empty_simplicial_complex
# ---------------------------------------------------------------------------------------------


@pytest.mark.parametrize("function", ["empty_hypergraph", "empty_dihypergraph", "empty_simplicial_complex"])
@pytest.mark.parametrize("how", ["none", "Hypergraph", "DiHypergraph", "SimplicialComplex", "instance"])
@pytest.mark.parametrize("default", [None, "Hypergraph", "DiHypergraph", "SimplicialComplex"])
def test_empty_networks_follow_xgi(function, how, default):
    def build(L):
        cu = None if how == "none" else L.SimplicialComplex([[1, 2]], name="s") if how == "instance" else getattr(L, how)
        args = (cu,) if default is None else (cu, getattr(L, default))
        return _state(getattr(L, function)(*args))

    ours, theirs = _both(build)
    assert ours == theirs


# ---------------------------------------------------------------------------------------------
# The core install: numpy and scipy only
# ---------------------------------------------------------------------------------------------


def test_pandas_and_networkx_stay_optional():
    """Without pandas and networkx the package imports, the constructors still refuse what they
    cannot read with XGI's XGIError, and the functions that need either say so."""
    code = """
import sys
sys.modules["pandas"] = None
sys.modules["networkx"] = None
import numpy as np
import hypergraph_rs as hr
H = hr.Hypergraph([[1, 2], [2, 3]])
assert hr.Hypergraph(np.array([[1, 0], [1, 1]])).num_edges == 2
for call, message in [
    (lambda: hr.Hypergraph(1), "Input data has unsupported type."),
    (lambda: hr.to_bipartite_pandas_dataframe(H), "requires pandas"),
    (lambda: hr.to_line_graph(H), "requires networkx"),
    (lambda: hr.to_encapsulation_dag(H), "requires networkx"),
]:
    try:
        call()
    except hr.exception.XGIError as e:
        assert message in str(e), str(e)
    else:
        raise AssertionError(message)
print("ok")
"""
    run = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=False)
    assert run.stdout.strip() == "ok", run.stderr
