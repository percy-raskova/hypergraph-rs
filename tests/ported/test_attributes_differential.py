"""Differential test of the attribute store against the real XGI 1.1 (the test-only oracle).

Node, edge and network attributes are Python dicts in both libraries: the values and keys are the
objects given (a tuple stays a tuple, `nan` and `inf` stay floats, an `int` key stays an `int`,
keys keep their insertion order), `H.nodes[n]` and `H.edges[e]` are the stored dicts, so a write
to one is a write to the network, and each way of copying a network copies the dicts as XGI does
(deep for `copy`, `dual` and the edges of a converted network, shallow for `subhypergraph` and the
nodes of a converted network). Every case runs on both libraries and compares the result, the
error and the warnings, with values compared by type as well as by value.

Two registered divergences are compared as the register says:

- D50: a weighted degree with a `float` weight is the correctly rounded total, a Python `float`;
  XGI's `sum` gives `np.float64` for numpy weights. The values are compared, then the type on its
  own.
- D55: `SimplicialComplex(H)` keeps a deep copy of a hypergraph's network attributes, XGI none.
"""

import math
import pickle
import random
import warnings

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

LIBS = (hr, xgi_real)


class Opaque:
    """An attribute value neither JSON nor a builtin: kept as the object itself."""

    def __repr__(self):
        return "Opaque()"


def _canon(v):
    """`v` as nested tuples that compare equal when the values are equal and of the same type, a
    NaN equal to a NaN, and dicts in their key order."""
    if isinstance(v, float) and math.isnan(v):
        return ("nan", type(v).__name__)
    if isinstance(v, (set, frozenset)):
        return (type(v).__name__, sorted(repr(_canon(x)) for x in v))
    if isinstance(v, dict):
        return ("dict", [(_canon(k), _canon(x)) for k, x in v.items()])
    if isinstance(v, (list, tuple)):
        return (type(v).__name__, [_canon(x) for x in v])
    if isinstance(v, Opaque):
        return ("Opaque",)
    return (type(v).__name__, repr(v))


def _both(build):
    """`build(lib)` on each library, warnings and errors included, canonicalised; (ours, theirs)."""
    out = []
    for lib in LIBS:
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            try:
                value = ("ok", _canon(build(lib)))
            except Exception as e:  # noqa: BLE001 - the exception is what is compared
                value = ("err", type(e).__name__, str(e))
        out.append((value, [str(w.message) for w in caught]))
    return out


def _assert_same(build):
    ours, theirs = _both(build)
    assert ours == theirs


def _directed(N):
    return isinstance(N, (hr.DiHypergraph, xgi_real.DiHypergraph))


def _state(N):
    """A network as data: nodes and edges in order, members, every attribute dict and the network
    attributes."""
    members = N.edges.dimembers(dtype=dict) if _directed(N) else N.edges.members(dtype=dict)
    return (
        type(N).__name__,
        list(N.nodes),
        list(N.edges),
        members,
        {n: N.nodes[n] for n in N.nodes},
        {e: N.edges[e] for e in N.edges},
        N._net_attr,
    )


def _values():
    return {
        "t": (1, 2),
        "s": {3, 4},
        "fs": frozenset({5}),
        "nan": float("nan"),
        "inf": float("inf"),
        "ninf": -float("inf"),
        "none": None,
        "nested": {"a": [1, {"b": (2,)}]},
        "obj": Opaque(),
        "z_first": 0,
        "a_last": 1,
    }


# ---------------------------------------------------------------------------------------------
# What is stored
# ---------------------------------------------------------------------------------------------


def test_hypergraph_keeps_values_keys_and_order():
    def build(lib):
        H = lib.Hypergraph([[1, 2], [2, 3]], name=("x", 1), z=1, a=2)
        H.add_node(9, **_values())
        H.add_nodes_from([(10, {1: "int key", "k": [1]}), 11], c=float("nan"))
        H.add_edge([9, 10], idx="e", **_values())
        H.add_edges_from([([1, 9], "f", {"w": (1,)}), ([2, 9], "g", {"w": {2}})], base=1)
        H.add_edges_from([([1, 10], {"w": 1.5})], base=2)
        # The dict form gives each edge an empty dict: XGI does not apply the keywords.
        H.add_edges_from({"h": [1, 11]}, base=3)
        H.set_node_attributes({1: {(1, 2): "tuple key"}})
        H.set_edge_attributes({"e": {2: "int"}})
        H[3] = "int network key"
        return _state(H)

    _assert_same(build)


def test_dihypergraph_keeps_values_keys_and_order():
    def build(lib):
        D = lib.DiHypergraph([([1, 2], [3])], name=("x", 1))
        D.add_node(9, **_values())
        D.add_nodes_from([(10, {1: "int key"}), 11], c=float("nan"))
        D.add_edge(([9], [10]), idx="e", **_values())
        D.add_edges_from([(([1], [9]), "f", {"w": (1,)})], base=1)
        D.add_edges_from({"h": ([1], [11])}, base=3)
        D.set_node_attributes({1: {(1, 2): "tuple key"}})
        D.set_edge_attributes({"e": {2: "int"}})
        D.set_edge_attributes(5, name="five")
        D.set_node_attributes({1: "one", 99: "x"}, name="nm")
        return _state(D)

    _assert_same(build)


def test_simplicial_complex_keeps_values_keys_and_order():
    def build(lib):
        S = lib.SimplicialComplex([[1, 2, 3]], name=("x", 1))
        S.add_simplex([3, 4], idx="e", **_values())
        S.add_simplices_from([([4, 5], "f", {"w": (1,)})], base=1)
        S.add_node(9, **_values())
        return _state(S)

    _assert_same(build)


@pytest.mark.parametrize("seed", range(8))
def test_random_attributes_round_trip(seed):
    """Random networks with random attribute values, set every way XGI offers."""

    def build(lib):
        rng = random.Random(seed)
        pool = [(1,), float("nan"), float("inf"), {2}, None, "s", 3, 2.5, [1, (2,)], {"k": 1}]
        H = lib.Hypergraph()
        for i in range(rng.randint(3, 8)):
            H.add_node(i, **{f"a{rng.randint(0, 3)}": rng.choice(pool)})
        for j in range(rng.randint(2, 6)):
            members = rng.sample(range(10), rng.randint(1, 4))
            H.add_edge(members, idx=f"e{j}", **{rng.choice(["w", "v"]): rng.choice(pool)})
        H.set_node_attributes({n: rng.choice(pool) for n in list(H.nodes)[::2]}, name="half")
        H.set_edge_attributes({e: {rng.choice(["d", 1, (1, 2)]): rng.choice(pool)} for e in H.edges})
        H.set_edge_attributes(rng.choice(pool), name="const")
        for n in list(H.nodes)[:2]:
            H.nodes[n][rng.choice(["x", 0])] = rng.choice(pool)
        return _state(H)

    _assert_same(build)


# ---------------------------------------------------------------------------------------------
# The dicts are the network's own
# ---------------------------------------------------------------------------------------------


def test_view_dicts_are_live():
    def build(lib):
        H = lib.Hypergraph([[1, 2], [2, 3]])
        H.nodes[1]["c"] = "red"
        H.edges[0]["w"] = (2,)
        H.nodes[2].update(a=1)
        del H.nodes[2]["a"]
        H._net_attr["n"] = 1
        H.nodes.attrs.asdict()[1]["via_stat"] = True
        d = H.nodes[1]
        H.add_node(1, more=2)  # updates the same dict in place
        return (_state(H), d, H.nodes[1] is d)

    _assert_same(build)


def test_scoped_view_items():
    """`view[id]` is `IDNotFound` for an id outside a view made with `H.nodes(bunch)`."""

    def build(lib):
        H = lib.Hypergraph([[1, 2], [2, 3]])
        D = lib.DiHypergraph([([1], [2]), ([2], [3])])
        out = []
        for get in (
            lambda: H.nodes([1])[2],
            lambda: H.edges([0])[1],
            lambda: D.nodes([1])[2],
            lambda: D.edges([0])[1],
            lambda: H.nodes([1, 2])[2],
            lambda: H.nodes[9],
        ):
            try:
                out.append(get())
            except Exception as e:  # noqa: BLE001
                out.append((type(e).__name__, str(e)))
        return out

    _assert_same(build)


def test_directed_edge_writes_keep_the_edge_order():
    def build(lib):
        D = lib.DiHypergraph([([1, 2], [3]), ([3], [1]), ([2], [1])])
        D.edges[0]["w"] = 1
        D.set_edge_attributes({1: {"w": 2}})
        D.set_edge_attributes(3, name="c")
        return (_state(D), list(D.edges))

    _assert_same(build)


def test_attrs_stat_values():
    def build(lib):
        H = lib.Hypergraph([[1, 2], [2, 3]])
        H.nodes[1]["k"] = (1, 2)
        return [
            H.nodes.attrs("k").asdict(),
            H.nodes.attrs("k", missing=float("nan")).asdict(),
            H.nodes.attrs.asdict(),
            list(H.nodes.filterby_attr("k", (1, 2))),
        ]

    _assert_same(build)


def test_weighted_degree_types_d50():
    def degrees(lib, w1, w2):
        H = lib.Hypergraph([[1, 2], [2, 3]])
        H.edges[0]["w"] = w1
        H.edges[1]["w"] = w2
        return H.degree(weight="w")

    # Exact totals (ints, bools, numpy ints) and errors are the same values of the same types.
    for w1, w2 in [(1, True), (np.int64(2), 3), (2, "s")]:
        _assert_same(lambda lib, w1=w1, w2=w2: degrees(lib, w1, w2))
    # D50: a float total is a Python float, equal to XGI's.
    ours = degrees(hr, np.float64(0.5), True)
    theirs = degrees(xgi_real, np.float64(0.5), True)
    assert ours == theirs
    assert {type(v) for v in ours.values()} == {float, int}


def test_keyword_attribute_names_must_be_strings():
    """`f(**{1: x})`: Python refuses a keyword that is not a `str` for XGI's methods, written in
    Python; the library refuses it too."""

    def build(lib):
        out = []
        H = lib.Hypergraph([[1, 2]])
        D = lib.DiHypergraph([([1], [2])])
        S = lib.SimplicialComplex([[1, 2]])
        calls = [
            lambda: lib.Hypergraph(**{1: 2}),
            lambda: lib.DiHypergraph(**{1: 2}),
            lambda: lib.SimplicialComplex(**{1: 2}),
            lambda: H.add_node(3, **{1: 2}),
            lambda: H.add_nodes_from([3], **{(1,): 2}),
            lambda: H.add_edge([1], **{1: 2}),
            lambda: H.add_edges_from([[1]], **{1: 2}),
            lambda: H.add_weighted_edges_from([([1], 2.0)], **{1: 2}),
            lambda: D.add_node(3, **{1: 2}),
            lambda: D.add_nodes_from([3], **{1: 2}),
            lambda: D.add_edge(([1], [2]), **{1: 2}),
            lambda: D.add_edges_from([([1], [2])], **{1: 2}),
            lambda: S.add_simplex([1, 3], **{1: 2}),
            lambda: S.add_simplices_from([[1, 3]], **{1: 2}),
            lambda: S.add_weighted_simplices_from([([1, 3], 2.0)], **{1: 2}),
        ]
        for call in calls:
            try:
                call()
                out.append("ok")
            except Exception as e:  # noqa: BLE001
                out.append((type(e).__name__, str(e)))
        out.extend([_state(H), _state(D), _state(S)])
        return out

    _assert_same(build)


def test_network_attribute_access():
    def build(lib):
        H = lib.Hypergraph([[1]], name=3.5)
        D = lib.DiHypergraph(name=("a",))
        out = [str(H), str(D)]
        for N in (H, D):
            for key in ("missing", [1]):
                try:
                    out.append(N[key])
                except Exception as e:  # noqa: BLE001
                    out.append((type(e).__name__, str(e)))
        return out

    _assert_same(build)


# ---------------------------------------------------------------------------------------------
# Copies
# ---------------------------------------------------------------------------------------------


def _with_nested(lib, cls="Hypergraph"):
    if cls == "DiHypergraph":
        N = lib.DiHypergraph([([1], [2, 3]), ([3], [4])], meta={"l": [1]})
    else:
        N = getattr(lib, cls)([[1, 2], [2, 3], [3, 4]], meta={"l": [1]})
    N.nodes[1]["l"] = [1]
    N.edges[0]["l"] = [1]
    return N


def _mutate_nested(N):
    N.nodes[1]["l"].append(2)
    N.edges[0]["l"].append(2)
    N._net_attr["meta"]["l"].append(2)


COPIES = {
    "copy": lambda lib, H: H.copy(),
    "dual": lambda lib, H: H.dual(),
    "subhypergraph": lambda lib, H: lib.subhypergraph(H, nodes=[1, 2, 3]),
    "lshift": lambda lib, H: H << type(H)(),
    "constructor": lambda lib, H: type(H)(H),
    "largest_connected_hypergraph": lambda lib, H: lib.largest_connected_hypergraph(H),
    "cleanup": lambda lib, H: H.cleanup(in_place=False),
    "pickle": lambda lib, H: pickle.loads(pickle.dumps(H)),
    "to_simplicial_complex": lambda lib, H: lib.SimplicialComplex(H),
}


@pytest.mark.parametrize("how", sorted(COPIES))
def test_copies_share_or_copy_as_xgi(how):
    def build(lib):
        H = _with_nested(lib)
        C = COPIES[how](lib, H)
        _mutate_nested(H)
        state = _state(C)
        if how == "to_simplicial_complex":
            # D55: compared apart below.
            state = state[:-1]
        return (state, C.is_frozen)

    _assert_same(build)
    if how == "to_simplicial_complex":
        H = _with_nested(hr)
        C = hr.SimplicialComplex(H)
        _mutate_nested(H)
        assert C._net_attr == {"meta": {"l": [1]}}
        assert xgi_real.SimplicialComplex(_with_nested(xgi_real))._net_attr == {}


@pytest.mark.parametrize("how", ["copy", "constructor", "pickle"])
def test_directed_copies_share_or_copy_as_xgi(how):
    def build(lib):
        D = _with_nested(lib, "DiHypergraph")
        C = COPIES[how](lib, D)
        _mutate_nested(D)
        return _state(C)

    _assert_same(build)


# ---------------------------------------------------------------------------------------------
# Methods that read or write attributes
# ---------------------------------------------------------------------------------------------


@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph"])
def test_set_attributes_errors_and_warnings(cls):
    def build(lib):
        if cls == "DiHypergraph":
            N = lib.DiHypergraph([([1], [2])])
        else:
            N = lib.Hypergraph([[1, 2]])
        out = []
        calls = [
            lambda: N.set_node_attributes(5),
            lambda: N.set_edge_attributes(5),
            lambda: N.set_node_attributes({1: 5}),
            lambda: N.set_edge_attributes({0: 5}),
            lambda: N.set_node_attributes([1, 2], name="x"),
            lambda: N.set_edge_attributes([1, 2], name="x"),
            lambda: N.set_node_attributes({7: {"a": 1}}),
            lambda: N.set_edge_attributes({7: {"a": 1}}),
            lambda: N.set_node_attributes({1: 2}, name=(1, 2)),
        ]
        for call in calls:
            try:
                out.append(("ok", call()))
            except Exception as e:  # noqa: BLE001
                out.append((type(e).__name__, str(e)))
        out.append(_state(N))
        return out

    _assert_same(build)


@pytest.mark.parametrize("rule", ["first", "union", "intersection"])
@pytest.mark.parametrize("rename", ["first", "tuple", "new"])
def test_merge_duplicate_edges(rule, rename):
    def build(lib):
        H = lib.Hypergraph()
        H.add_edges_from(
            [
                ([1, 2], "a", {"c": "red", "w": 1, "l": [1]}),
                ([2, 1], "b", {"c": "blue"}),
                ([3], "c", {"c": "x"}),
                ([1, 2], "d", {"c": "red", "w": 1}),
            ]
        )
        H.merge_duplicate_edges(rename=rename, merge_rule=rule, multiplicity=("m", 1))
        return _state(H)

    _assert_same(build)


def test_cleanup_and_relabel_stamp_labels():
    def build(lib):
        H = lib.Hypergraph([["a", "b"], ["b", "c"], ["a", "b"], [], ["z"]])
        H.add_node("iso", k=(1,))
        D = lib.DiHypergraph([(["a"], ["b"]), ([], [])])
        D.add_node("iso")
        S = lib.SimplicialComplex([["a", "b", "c"]])
        S.add_node("iso", k=1)
        out = [_state(H.cleanup(in_place=False)), _state(D.cleanup(in_place=False))]
        out.append(_state(lib.convert_labels_to_integers(S, label_attribute=(0,))))
        H.cleanup(relabel=True)
        out.append(_state(H))
        return out

    _assert_same(build)


def test_equal_compares_objects():
    def build(lib):
        A = lib.Hypergraph([[(1, 2), "x"]])
        B = lib.Hypergraph([[(1, 2), "x"]])
        out = [A == B, lib.equal(A, B)]
        B.nodes["x"]["c"] = float("nan")
        out.append(A == B)
        A.nodes["x"]["c"] = B.nodes["x"]["c"]  # the same NaN object: `==` on dicts finds it
        out.append(A == B)
        C = lib.Hypergraph([["x", (1, 2)]])
        C.add_edge([(1, 2), "x"])
        out.append(lib.equal(A, C, compare_edge_ids=False))
        out.append(lib.equal(A, C, compare_edge_ids=False, compare_attrs=False))
        D1 = lib.DiHypergraph([([1], [2])])
        D2 = lib.DiHypergraph([([1], [2])])
        out.append(D1 == D2)
        D2.edges[0]["w"] = 1
        out.append(D1 == D2)
        out.append(A == 5)
        return out

    _assert_same(build)


def test_hif_keeps_attributes():
    def build(lib):
        H = lib.Hypergraph([[1, 2], [2, 3]], name="n")
        H.nodes[1]["v"] = float("nan")
        H.nodes[2]["v"] = float("inf")
        H.edges[0]["w"] = 2.5
        return [lib.to_hif_dict(H), lib.to_hif_dict(H, convert_nans=True)]

    _assert_same(build)


# ---------------------------------------------------------------------------------------------
# Reference cycles
# ---------------------------------------------------------------------------------------------


class _SameHash:
    """A hashable id that refers back to its network."""

    def __init__(self, net):
        self.net = net

    def __hash__(self):
        return 7

    def __eq__(self, other):
        return self is other


@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph", "SimplicialComplex"])
@pytest.mark.parametrize(
    "how", ["net", "node", "edge", "node view", "edge view", "id", "stat", "subclass"]
)
def test_a_network_in_a_cycle_is_collected(cls, how):
    """A network that refers to itself through a network, node or edge attribute, a view, an id
    or a stat is freed by the cycle collector, with what it holds, as XGI's is."""

    def build(lib):
        import gc
        import weakref

        net_cls = getattr(lib, cls)
        if how == "subclass":
            net_cls = type("Sub", (net_cls,), {})
        N = net_cls()
        if cls == "DiHypergraph":
            N.add_edge(([1], [2]))
        elif cls == "SimplicialComplex":
            N.add_simplex([1, 2])
        else:
            N.add_edge([1, 2])
        held = Opaque()
        alive = weakref.ref(held)
        edge = next(iter(N.edges))
        if how in ("net", "subclass"):
            N["held"], N["self"] = held, N
        elif how == "node":
            N.set_node_attributes({1: {"held": held, "net": N}})
        elif how == "edge":
            N.set_edge_attributes({edge: {"held": held, "net": N}})
        elif how == "node view":
            N["held"], N["view"] = held, N.nodes.filterby("degree", 1)
        elif how == "edge view":
            N["held"], N["view"] = held, N.edges
        elif how == "id":
            N["held"] = held
            N.add_node(_SameHash(N))
        elif how == "stat":
            N["held"], N["stat"] = held, N.nodes.degree
        del N, held
        gc.collect()
        return alive() is None

    ours, theirs = _both(build)
    assert ours == theirs == (("ok", ("bool", "True")), [])


def test_a_collected_network_leaves_a_dict_held_elsewhere_intact():
    """Breaking a cycle drops the network's references to its attribute dicts but does not empty
    them: a dict still held elsewhere keeps its items."""
    import gc

    def build(lib):
        H = lib.Hypergraph([[1, 2]])
        H["self"] = H
        H.set_node_attributes({1: {"color": "red"}})
        H.set_edge_attributes({0: {"w": 2}})
        node, edge = H.nodes[1], H.edges[0]
        del H
        gc.collect()
        return [node, edge]

    _assert_same(build)
