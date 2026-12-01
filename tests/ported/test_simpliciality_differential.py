"""Differential test of the simpliciality measures against the real XGI 1.1 (the test-only oracle).

The library counts subfaces instead of looking each one up, so its measures are exact for edges
of any size, and it takes XGI's floating-point steps, so on every hypergraph XGI can finish the
results are XGI's bit for bit, of the same type: a `float`, or an `int` where XGI's arithmetic
stays in integers (`simplicial_edit_distance(normalize=False)`, and the `0` and `1` of
`mean_face_edit_distance` and `face_edit_simpliciality` with no face to measure).

D86 is compared as the register says: with `min_size=0` the empty set is a subface of every face,
and the library counts it missing once, where XGI counts it once per maximal face that shares no
node with an earlier one.
"""

import math
import random

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

SEEDS = range(40)
MEASURES = [
    ("simplicial_fraction", False),
    ("edit_simpliciality", False),
    ("face_edit_simpliciality", False),
    ("simplicial_edit_distance", True),
    ("mean_face_edit_distance", True),
]


def _canon(v):
    if isinstance(v, float) and math.isnan(v):
        return ("nan", type(v).__name__)
    return (type(v).__name__, repr(v))


def _edges(seed):
    rng = random.Random(seed)
    n = rng.randint(1, 9)
    edges = [rng.sample(range(n), rng.randint(1, n)) for _ in range(rng.randint(1, 10))]
    # Some faces of the edges, so that some edges are simplices and some faces are shared.
    for e in list(edges)[:4]:
        if len(e) > 2 and rng.random() < 0.7:
            edges.append(rng.sample(e, rng.randint(2, len(e) - 1)))
    return edges


def _measure(lib, edges, name, args):
    return _canon(getattr(lib, name)(lib.Hypergraph(edges), *args))


def _calls(min_sizes):
    for name, has_normalize in MEASURES:
        for m in min_sizes:
            for exclude in (False, True):
                for normalize in (True, False) if has_normalize else (None,):
                    args = (m, exclude) if normalize is None else (m, exclude, normalize)
                    yield name, args


@pytest.mark.parametrize("seed", SEEDS)
def test_measures_equal_xgi_bit_for_bit(seed):
    edges = _edges(seed)
    for name, args in _calls((1, 2, 3)):
        assert _measure(hr, edges, name, args) == _measure(xgi_real, edges, name, args), (
            edges, name, args
        )


def _maximal(edges):
    sets = [frozenset(e) for e in edges]
    return [s for s in sets if not any(s < t for t in sets)]


def _missing_once(edges, m, exclude):
    """The subfaces of `m` or more members missing from the hypergraph, each counted once."""
    present = {frozenset(e) for e in edges}
    faces = [f for f in _maximal(edges) if len(f) >= m + exclude]
    missing = set()
    for f in faces:
        for k in range(m, len(f)):
            for s in _subsets(sorted(f), k):
                if s not in present:
                    missing.add(s)
    return len(missing)


def _subsets(items, k):
    from itertools import combinations

    return (frozenset(c) for c in combinations(items, k))


@pytest.mark.parametrize("seed", SEEDS)
def test_min_size_zero_counts_the_empty_set_once_d86(seed):
    edges = _edges(seed)
    for name, args in _calls((0,)):
        ours, theirs = _measure(hr, edges, name, args), _measure(xgi_real, edges, name, args)
        if name in ("simplicial_edit_distance", "edit_simpliciality"):
            continue
        assert ours == theirs, (edges, name, args)
    for exclude in (False, True):
        H, G = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
        faces = [f for f in _maximal(edges) if len(f) >= exclude]
        if not faces:
            continue
        ours = hr.simplicial_edit_distance(H, 0, exclude, False)
        theirs = xgi_real.simplicial_edit_distance(G, 0, exclude, False)
        assert ours == _missing_once(edges, 0, exclude)
        # XGI counts the (missing) empty set once more for each maximal face, in edge order,
        # that shares no node with an earlier one.
        order = [frozenset(G.edges.members(e)) for e in G.edges.maximal().filterby("size", exclude, "geq")]
        roots = sum(not any(f & g for g in order[:i]) for i, f in enumerate(order))
        assert theirs == ours + roots - 1


def test_a_face_of_100_nodes_is_counted_exactly():
    H = hr.Hypergraph([list(range(100))])
    count = hr.simplicial_edit_distance(H, normalize=False)
    assert type(count) is int and count == 2**100 - 102
    assert hr.simplicial_edit_distance(H) == 1.0
    assert hr.edit_simpliciality(H) == 0.0
    assert hr.simplicial_fraction(H) == 0.0
    assert hr.mean_face_edit_distance(H) == 1.0
    assert hr.mean_face_edit_distance(H, normalize=False) == float(2**100 - 102)


def test_overlapping_large_faces_share_their_missing_subfaces():
    """Two faces of 70 nodes meeting in 60: a subface of both is missing once."""
    a, b = list(range(70)), list(range(10, 80))
    H = hr.Hypergraph([a, b, a[:2]])

    def faces_from_2(n):
        return 2**n - 1 - n

    expected = 2 * faces_from_2(70) - faces_from_2(60) - 3
    assert hr.simplicial_edit_distance(H, normalize=False) == expected
    assert hr.simplicial_edit_distance(H) == expected / (3 - 2 + expected)


def test_a_full_simplex_of_12_nodes_is_a_simplex():
    from itertools import combinations

    nodes = range(12)
    edges = [list(c) for k in range(2, 13) for c in combinations(nodes, k)]
    H = hr.Hypergraph(edges)
    assert hr.simplicial_edit_distance(H, normalize=False) == 0
    assert hr.simplicial_fraction(H) == 1.0
    assert hr.face_edit_simpliciality(H) == 1.0


def test_the_local_measures_have_xgi_types():
    edges = [[1, 2, 3], [3, 4]]
    for stat in ("local_simplicial_fraction", "local_edit_simpliciality", "local_face_edit_simpliciality"):
        ours = {n: _canon(v) for n, v in getattr(hr.Hypergraph(edges).nodes, stat).asdict().items()}
        theirs = {n: _canon(v) for n, v in getattr(xgi_real.Hypergraph(edges).nodes, stat).asdict().items()}
        assert ours == theirs, stat
