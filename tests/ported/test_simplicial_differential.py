"""Differential test of SimplicialComplex and of subclassing against the real XGI 1.1 (the test-only
oracle).

The same random complexes are built by both libraries through every way in: the constructor from a
list, a dict, a Hypergraph and another complex, `add_simplex`, the five formats of
`add_simplices_from`, `add_weighted_simplices_from`, `max_order` and `close`. The nodes, the
simplices with their ids, the attributes and the edge-id counter are compared, in order: the face
ids follow XGI's own order, its set of faces, so string nodes are compared under whatever
`PYTHONHASHSEED` the run has. Registered divergences are compared as the register says: D44
(`max_order` caps the faces), D54 (an error part-way leaves the complex closed), D55
(`SimplicialComplex(H)` keeps H's network attributes), D56 (`remove_node_from_edge` and
`double_edge_swap` refused), D57 (`dual`, `subhypergraph` and `largest_connected_hypergraph` of a
complex), D58 (`remove_simplex_ids_from` checks every id first), D59 (a repeated node gives no
singleton face) and D60 (an empty first simplex is skipped).
"""

import copy
import pickle
import random
import warnings

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(20)


def _state(S):
    return (
        list(S.nodes),
        S.edges.members(dtype=dict),
        {n: dict(S.nodes[n]) for n in S.nodes},
        {e: dict(S.edges[e]) for e in S.edges},
        dict(S._net_attr),
        S._edge_uid,
    )


def _both(build):
    """`build(lib)` on each library, warnings and errors included."""
    out = []
    for lib in (xgi_real, hr):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            try:
                value = ("ok", build(lib))
            except Exception as e:  # noqa: BLE001 - the exception is what is compared
                value = ("err", type(e).__name__, str(e))
        out.append((value, [str(w.message) for w in caught]))
    return out


def _simplices(rng, nodes, n, max_size):
    return [rng.sample(nodes, rng.randint(1, min(max_size, len(nodes)))) for _ in range(n)]


def _nodes(rng):
    if rng.random() < 0.5:
        return list(range(rng.randint(3, 9)))
    return [f"n{i}" for i in range(rng.randint(3, 9))]


@pytest.mark.parametrize("seed", SEEDS)
def test_constructor_from_a_list(seed):
    rng = random.Random(seed)
    data = _simplices(rng, _nodes(rng), rng.randint(1, 6), 4)
    ours, theirs = _both(lambda L: _state(L.SimplicialComplex(data, name="s")))[::-1]
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_constructor_from_a_dict_and_from_pairs(seed):
    rng = random.Random(seed)
    nodes = _nodes(rng)
    data = {f"s{i}": m for i, m in enumerate(_simplices(rng, nodes, rng.randint(1, 5), 4))}
    ours, theirs = _both(lambda L: _state(L.SimplicialComplex(data)))[::-1]
    assert ours == theirs
    pairs = [(m, i) for i, m in data.items()]
    ours, theirs = _both(lambda L: _state(L.SimplicialComplex(pairs)))[::-1]
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_constructor_from_a_hypergraph_and_a_complex(seed):
    rng = random.Random(seed)
    nodes = _nodes(rng)
    edges = _simplices(rng, nodes, rng.randint(1, 5), 4)

    def build(L):
        H = L.Hypergraph(edges)
        H.add_node("lonely", c=1)
        H.set_edge_attributes({e: {"w": i} for i, e in enumerate(H.edges)})
        S = L.SimplicialComplex(H)
        # D55: the library keeps H's network attributes; H has none here
        return _state(S), _state(L.SimplicialComplex(S, name="t"))

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_add_simplex_one_at_a_time(seed):
    rng = random.Random(seed)
    nodes = _nodes(rng)
    simplices = _simplices(rng, nodes, rng.randint(1, 6), 5)

    def build(L):
        S = L.SimplicialComplex()
        for i, m in enumerate(simplices):
            if i % 3 == 1:
                S.add_simplex(m, idx=f"x{i}", w=i)
            elif i % 3 == 2:
                S.add_simplex(set(m), idx=0)  # a taken id warns unless the simplex is present
            else:
                S.add_simplex(m)
        return _state(S)

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("fmt", [1, 2, 3, 4, 5])
def test_add_simplices_from_every_format(seed, fmt):
    rng = random.Random(seed)
    nodes = _nodes(rng)
    simplices = _simplices(rng, nodes, rng.randint(1, 6), 4)
    if fmt == 1:
        bunch = simplices
    elif fmt == 2:
        bunch = [(m, f"id{i}") for i, m in enumerate(simplices)]
    elif fmt == 3:
        bunch = [(m, {"w": i}) for i, m in enumerate(simplices)]
    elif fmt == 4:
        bunch = [(m, 10 + i, {"w": i}) for i, m in enumerate(simplices)]
    else:
        bunch = {f"d{i}": m for i, m in enumerate(simplices)}

    def build(L):
        S = L.SimplicialComplex([nodes[:2]])
        S.add_simplices_from(bunch, color="red")
        return _state(S)

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_add_weighted_simplices_from_and_close(seed):
    rng = random.Random(seed)
    nodes = _nodes(rng)
    simplices = _simplices(rng, nodes, rng.randint(1, 5), 4)
    weighted = [(*m, rng.random()) for m in simplices]

    def build(L):
        S = L.SimplicialComplex()
        S.add_weighted_simplices_from(weighted, weight="p")
        T = L.SimplicialComplex()
        for m in simplices:
            T.add_simplices_from([m], max_order=len(m) - 1)
        T.close()
        return _state(S), _state(T)

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


@pytest.mark.parametrize("seed", SEEDS)
def test_max_order_len_minus_two_agrees(seed):
    # D44: below len - 2 the library caps the faces; at len - 2 both add every proper face
    rng = random.Random(seed)
    nodes = _nodes(rng)
    simplices = [rng.sample(nodes, 3) for _ in range(rng.randint(1, 4))]

    def build(L):
        S = L.SimplicialComplex()
        S.add_simplices_from(simplices + [nodes[:2]], max_order=1)
        return _state(S)

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


def test_removal_and_lookups_agree():
    def build(L):
        S = L.SimplicialComplex([[1, 2, 3], [3, 4], [4, 5, 6]], name="s")
        S.remove_simplex_id(1)
        members = S.edges.members(dtype=dict)
        face = next(e for e, m in members.items() if m == {5, 6})
        S.remove_simplex_ids_from([face, 0, face])
        S.remove_node(6)
        S.remove_nodes_from([5])
        return _state(S), S.has_simplex([2, 3]), str(S), S.nodes.degree.asdict()

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


@pytest.mark.parametrize(
    "call",
    [
        lambda S: S.add_edge([1, 2]),
        lambda S: S.add_edges_from([[1, 2]]),
        lambda S: S.add_weighted_edges_from([[1, 2, 3]]),
        lambda S: S.remove_edge(0),
        lambda S: S.remove_edges_from([0]),
        lambda S: S.add_node_to_edge(0, 9),
        lambda S: S.merge_duplicate_edges(),
    ],
)
def test_refusals_agree(call):
    ours, theirs = _both(lambda L: call(L.SimplicialComplex([[1, 2, 3]])))[::-1]
    assert ours == theirs


def test_refused_editors_change_nothing():
    """D56: XGI's inherited methods fail with AttributeError, the library refuses them."""
    for call in (lambda S: S.remove_node_from_edge(0, 1), lambda S: S.double_edge_swap(1, 4, 2, 1)):
        for lib, err in ((xgi_real, AttributeError), (hr, hr.exception.XGIError)):
            S = lib.SimplicialComplex([[1, 2, 3], [3, 4]])
            before = _state(S)
            with pytest.raises(err):
                call(S)
            assert _state(S) == before


def test_subclasses_behave_as_in_xgi():
    def build(L):
        class Mine(L.Hypergraph):
            def __init__(self, data=None, extra=0, **attr):
                super().__init__(data, **attr)
                self.extra = extra

        class MineSC(L.SimplicialComplex):
            pass

        H = Mine([[1, 2], [2, 3]], extra=5, name="m")
        H.add_node(9)
        S = MineSC([[1, 2, 3]])
        return (
            type(H).__name__,
            H.extra,
            _state(H),
            type(H.copy()).__name__,
            type(copy.deepcopy(H)).__name__,
            type(H.dual()).__name__,
            _state(H.dual()),
            type(L.subhypergraph(H, nodes=[1, 2])).__name__,
            type(L.largest_connected_hypergraph(H)).__name__,
            type(L.convert_labels_to_integers(H)).__name__,
            type(S.copy()).__name__,
            _state(S),
        )

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


class Picklable(hr.Hypergraph):
    pass


class PicklableSC(hr.SimplicialComplex):
    pass


def test_a_subclass_pickles_as_itself():
    H = Picklable([[1, 2]], name="p")
    H.tag = 1
    R = pickle.loads(pickle.dumps(H))
    assert type(R) is Picklable
    assert _state(R) == _state(H)
    assert not hasattr(R, "tag")  # XGI's __getstate__ holds the data only
    S = PicklableSC([[1, 2, 3]])
    assert type(pickle.loads(pickle.dumps(S))) is PicklableSC


def test_network_attributes_follow_xgi():
    def build(L):
        H = L.Hypergraph([[1, 2]], name="a", x=1)
        D = L.DiHypergraph([([1], [2])], name="d")
        S = L.SimplicialComplex([[1, 2]], name="s")
        return (
            dict(L.Hypergraph(H, name="b")._net_attr),
            dict(L.Hypergraph(S)._net_attr),
            dict(L.DiHypergraph(D)._net_attr),
            dict(L.SimplicialComplex(S, name="t")._net_attr),
        )

    ours, theirs = _both(build)[::-1]
    assert ours == theirs


def test_dual_keeps_an_isolated_node_as_an_empty_edge():
    def build(L):
        H = L.Hypergraph([[3, 1], [2, 1, 5]], name="h")
        H.add_node(9, c=1)
        H.set_edge_attributes({0: {"w": 2}})
        return _state(H.dual())

    ours, theirs = _both(build)[::-1]
    assert ours == theirs
    H = hr.Hypergraph([[1, 2]])
    H.add_node(3)
    assert _state(H.dual().dual())[:2] == _state(H)[:2]
