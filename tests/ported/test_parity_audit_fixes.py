"""Tests for the silent differences the 2026-11-30 parity audit found and fixed.

Repo-authored: they import the library as `xgi` and never touch the real XGI. The measurements behind
them are in docs/superpowers/specs/evidence/2026-11-30-parity-audit-fixes.md.
"""

import pytest

import hypergraph_rs as xgi
from hypergraph_rs._hypergraph_rs_core import _extract_seed


def test_maximal_keeps_maximal_multiedges_by_default():
    H = xgi.Hypergraph([[1, 2, 3], [1, 2, 3], [1, 2]])
    assert set(H.edges.maximal()) == {0, 1}
    assert set(H.edges.maximal(strict=False)) == {0, 1}
    assert set(H.edges.maximal(strict=True)) == set()


def test_simplicial_complex_takes_incoming_data_by_keyword():
    S = xgi.SimplicialComplex(incoming_data=[[1, 2, 3]], name="s")
    assert S.num_edges == 4
    assert S["name"] == "s"


def _sizes(S):
    return sorted(len(m) for m in S.edges.members(dtype=list))


def test_max_order_len_minus_two_adds_the_proper_faces():
    S = xgi.SimplicialComplex()
    S.add_simplices_from([[1, 2, 3, 4]], max_order=2)
    assert _sizes(S) == [2] * 6 + [3] * 4
    assert S._edge_uid == 11


def test_max_order_caps_the_faces_it_adds():
    """D44: XGI 1.1 would add the four triangles as well."""
    S = xgi.SimplicialComplex()
    S.add_simplices_from([[1, 2, 3, 4]], max_order=1)
    assert _sizes(S) == [2] * 6
    assert S._edge_uid == 7
    assert all(S.edges[e] == {} for e in S.edges)


def test_max_order_zero_keeps_only_the_nodes():
    S = xgi.SimplicialComplex()
    S.add_simplices_from([[1, 2, 3]], max_order=0)
    assert S.num_edges == 0
    assert sorted(S.nodes) == [1, 2, 3]


def test_max_order_spends_an_auto_id_on_the_dropped_simplex():
    S = xgi.SimplicialComplex()
    S.add_simplices_from([([1, 2, 3], {"c": 1}), ([4, 5], {"c": 2})], max_order=1)
    # id 0 goes to the dropped simplex; the simplex kept is numbered before the faces, as in XGI
    assert S.edges[1] == {"c": 2}
    assert S.edges.members(1) == {4, 5}
    assert _sizes(S) == [2] * 4


def test_max_order_on_the_dict_form_spends_no_id():
    S = xgi.SimplicialComplex()
    S.add_simplices_from({"a": [1, 2, 3]}, max_order=1)
    assert "a" not in S.edges
    assert _sizes(S) == [2] * 3
    assert S._edge_uid == 3


def test_max_order_is_not_stored_as_an_attribute():
    S = xgi.SimplicialComplex()
    S.add_simplices_from([[1, 2]], max_order=3)
    assert S.edges[0] == {}


def test_weighted_simplices_accept_max_order():
    S = xgi.SimplicialComplex()
    S.add_weighted_simplices_from([(1, 2, 3, 0.5)], max_order=1)
    assert _sizes(S) == [2] * 3


@pytest.mark.parametrize(
    "make",
    [
        lambda: xgi.Hypergraph([[1, 2], [1, 2], [3]]),
        lambda: xgi.DiHypergraph([([1], [2]), ([2], [3])]),
    ],
)
def test_cleanup_returns_the_network(make):
    H = make()
    assert H.cleanup() is H
    assert H.cleanup(in_place=True) is H
    other = H.cleanup(in_place=False)
    assert type(other) is type(H) and other is not H


def test_seed_none_draws_a_fresh_seed():
    assert isinstance(_extract_seed(None), int)
    draws = {
        tuple(sorted(tuple(sorted(m)) for m in xgi.random_hypergraph(30, [0.2, 0.02]).edges.members(dtype=list)))
        for _ in range(3)
    }
    assert len(draws) > 1


def test_an_integer_seed_still_repeats():
    a = xgi.random_hypergraph(30, [0.2, 0.02], seed=5).edges.members(dtype=list)
    b = xgi.random_hypergraph(30, [0.2, 0.02], seed=5).edges.members(dtype=list)
    assert a == b
