"""Differential test of the network properties on a DiHypergraph against the real XGI 1.1 (the oracle).

For a DiHypergraph each property is XGI's code over the network's stats, so it gives XGI's answer, except
``max_edge_order`` and ``is_possible_order``, which count a directed edge's tail and head together (D69).
"""

import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

NETWORKS = {
    "mixed": ([([1, 2], [3]), ([1], [2]), ([4], [1, 2, 3]), ([5], [6])], [9]),
    "uniform": ([([1], [2]), ([2], [3]), ([3], [1])], []),
    "one-sided": ([([], [1, 2]), ([3], []), ([1, 2], [3])], [7]),
    "edgeless": ([], [1, 2]),
}

CALLS = [
    ("num_edges_order", ()),
    ("num_edges_order", (0,)),
    ("num_edges_order", (1,)),
    ("num_edges_order", (2,)),
    ("is_uniform", ()),
    ("edge_neighborhood", (1,)),
    ("edge_neighborhood", (1, True)),
    ("degree_counts", ()),
    ("degree_counts", (1,)),
    ("degree_histogram", ()),
    ("unique_edge_sizes", ()),
    ("density", ()),
    ("density", (1,)),
    ("density", (None, 1)),
    ("density", (None, 2, True)),
    ("density", (0, None, True)),
    ("density", (9,)),
    ("incidence_density", ()),
    ("incidence_density", (1,)),
    ("incidence_density", (None, 1, True)),
    ("incidence_density", (9,)),
]


def _network(lib, name):
    edges, nodes = NETWORKS[name]
    DH = lib.DiHypergraph(edges)
    DH.add_nodes_from(nodes)
    return DH


def _outcome(lib, name, fname, args):
    try:
        return ("returns", repr(getattr(lib, fname)(_network(lib, name), *args)))
    except Exception as e:  # noqa: BLE001 - the error itself is compared
        return ("raises", type(e).__name__, str(e))


@pytest.mark.parametrize("fname, args", CALLS)
@pytest.mark.parametrize("name", sorted(NETWORKS))
def test_property_of_a_dihypergraph_is_xgis(name, fname, args):
    assert _outcome(hr, name, fname, args) == _outcome(xgi_real, name, fname, args)


def test_max_edge_order_counts_tail_and_head():
    """D69: the order of the largest directed edge, where XGI counts the two sides of every edge."""
    DH = _network(hr, "mixed")
    assert hr.max_edge_order(DH) == 3 == max(DH.edges.order.aslist())
    assert xgi_real.max_edge_order(_network(xgi_real, "mixed")) == 1
    assert [hr.is_possible_order(DH, d) for d in (-1, 0, 2, 3, 4)] == [False, True, True, True, False]
    assert [xgi_real.is_possible_order(_network(xgi_real, "mixed"), d) for d in (2, 3)] == [False, False]
    assert hr.max_edge_order(_network(hr, "edgeless")) == 0 == xgi_real.max_edge_order(_network(xgi_real, "edgeless"))
    assert hr.max_edge_order(hr.DiHypergraph()) is None is xgi_real.max_edge_order(xgi_real.DiHypergraph())


def test_cut_to_order_cuts_a_dihypergraph():
    """D69: cut_to_order keeps the directed edges of order at most the given one."""
    cut = hr.cut_to_order(_network(hr, "mixed"), 1)
    assert cut.edges.dimembers(dtype=dict) == {1: ({1}, {2}), 3: ({5}, {6})}
    assert hr.cut_to_order(_network(hr, "mixed"), 3).num_edges == 4
    with pytest.raises(hr.exception.XGIError, match="less than or equal to 3"):
        hr.cut_to_order(_network(hr, "mixed"), 4)
    theirs = xgi_real.cut_to_order(_network(xgi_real, "mixed"), 1)
    assert theirs.num_edges == 4
