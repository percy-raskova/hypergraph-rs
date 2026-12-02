"""Differential test of the 2026-12-02 register review against the real XGI 1.1 (the oracle).

The review went through every register entry not classed as an upstream bug, and either fixed the
library to XGI's behaviour or showed that XGI's behaviour is a bug.

- REV-1 and REV-2 (retired): ``max_edge_order`` and ``is_uniform`` give -1 when every edge left is
  empty, as XGI does, since an empty edge's order is -1; ``is_possible_order`` agrees on each network.
- D94: ``is_possible_order`` on a network with no nodes is False; XGI compares ``d`` with ``None``.
- D19: ``complete_hypergraph(n, max_order=0, include_singletons=False)`` is what XGI gives under
  ``python -O``; without ``-O``, XGI's ``assert`` raises a bare ``AssertionError``.
- D41: XGI's ``add_edge`` overwrites an edge when its counter is lowered; the library's counter cannot be.
- D84: ``uniform_erdos_renyi_model(n, 0, p)`` is refused, as XGI's documented ``m : int > 0`` says.
- D30 (retired) and D95: ``uniform_configuration_model`` runs XGI's algorithm, with XGI's warning and
  errors, and leaves the caller's ``k`` as it was; XGI raises the degrees in ``k``.
"""

import subprocess
import sys
import warnings

import pytest

xgi = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402

# Edge sizes: each fixture is a list of the sizes of its edges.
SIZES = [[], [0], [1], [2], [3], [0, 0], [0, 1], [0, 2], [0, 3], [0, 0, 1], [0, 1, 1], [1, 1], [0, 2, 3], [2, 2]]


def _orders(lib, sizes, with_node):
    H = lib.Hypergraph()
    if with_node:
        H.add_node("n")
    label = 100
    for s in sizes:
        H.add_edge(list(range(label, label + s)))
        label += s
    max_order, uniform = lib.max_edge_order(H), lib.is_uniform(H)
    possible = []
    for d in (-1, 0, 1, 2):
        try:
            possible.append(lib.is_possible_order(H, d))
        except TypeError as e:
            possible.append(("TypeError", str(e)))
    return (max_order, type(max_order)), (uniform, type(uniform)), possible


@pytest.mark.parametrize("with_node", [True, False])
@pytest.mark.parametrize("sizes", SIZES, ids=str)
def test_orders_of_empty_edges_are_minus_one(sizes, with_node):
    ours, theirs = _orders(hr, sizes, with_node), _orders(xgi, sizes, with_node)
    if not sizes and not with_node:
        # D94: no nodes, so max_edge_order is None, which XGI compares d with.
        assert ours[:2] == theirs[:2]
        assert ours[2] == [False] * 4
        assert theirs[2][1:] == [("TypeError", "'<=' not supported between instances of 'int' and 'NoneType'")] * 3
        return
    assert ours == theirs


def test_only_empty_edges():
    for lib in (hr, xgi):
        H = lib.Hypergraph()
        H.add_edge([])
        H.add_edge([1])
        assert lib.max_edge_order(H) == 0
        assert lib.is_uniform(H) == -1  # the singleton is discarded, the empty edge is (-1)-uniform
        H = lib.Hypergraph()
        H.add_edge([])
        assert lib.max_edge_order(H) == -1
        assert lib.max_edge_order(H) + 1 == 0


def test_complete_hypergraph_max_order_0_without_singletons():
    """D19: XGI's argument check is an ``assert``, so ``python -O`` drops it."""
    H = hr.complete_hypergraph(4, max_order=0, include_singletons=False)
    assert (H.num_nodes, H.num_edges) == (4, 0)
    with pytest.raises(AssertionError) as e:
        xgi.complete_hypergraph(4, max_order=0, include_singletons=False)
    assert str(e.value) == ""
    code = "import xgi; H = xgi.complete_hypergraph(4, max_order=0, include_singletons=False); print(H.num_nodes, H.num_edges)"
    run = subprocess.run([sys.executable, "-O", "-c", code], capture_output=True, text=True, check=True)
    assert run.stdout.split() == ["4", "0"]


def test_edge_counter_cannot_be_lowered():
    """D41: lowering XGI's counter makes add_edge overwrite edge 0 and leaves 1 and 2 members of it."""
    H = xgi.Hypergraph([[1, 2], [3, 4]])
    H._edge_uid = 0
    H.add_edge([5, 6])
    assert dict(H._edge) == {0: {5, 6}, 1: {3, 4}}
    assert H._node[1] == {0} and H._node[2] == {0}
    for net in (hr.Hypergraph([[1, 2], [3, 4]]), hr.DiHypergraph([([1], [2])]), hr.SimplicialComplex([[1, 2]])):
        with pytest.raises(AttributeError):
            net._edge_uid = 0


@pytest.mark.parametrize("p_type", ["prob", "degree"])
def test_erdos_renyi_edge_size_0(p_type):
    """D84: XGI documents m > 0 and does not check it."""
    assert "m : int > 0" in xgi.uniform_erdos_renyi_model.__doc__
    with pytest.raises(ValueError, match="the edge size m must be at least 1"):
        hr.uniform_erdos_renyi_model(10, 0, 0.5, p_type=p_type, seed=1)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        if p_type == "prob":
            assert xgi.uniform_erdos_renyi_model(10, 0, 0.5, p_type=p_type, seed=1).edges.members() == {0: set()}
        else:
            with pytest.raises(ValueError, match=r"Probability not in \[0, 1\]."):
                xgi.uniform_erdos_renyi_model(10, 0, 0.5, p_type=p_type, seed=1)


def _config(lib, k, m):
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        try:
            H = lib.uniform_configuration_model(dict(k), m, seed=1)
            out = ("ok", sorted(H.nodes), {len(e) for e in H.edges.members().values()} <= {m})
        except Exception as e:
            out = (type(e).__name__, str(e))
    return out, [(w.category.__name__, str(w.message)) for w in caught]


NOT_REALIZABLE = ("UserWarning", "This degree sequence is not realizable. Increasing the degree of random nodes so that it is.")

CONFIG_CASES = [
    ({0: 1, 1: 1, 2: 1}, 3),
    ({0: 1, 1: 1}, 3),
    ({0: 1, 1: 1, 2: 1}, 5),
    ({0: 1}, 5),
    ({0: 1}, 0),
    ({}, 0),
    ({}, 2),
    ({0: 1, 1: 0}, -1),
    ({0: 1, 1: 2}, -2),
    ({"a": 2.0, "b": 1}, 3),
    ({"a": True, "b": 2}, 3),
]


@pytest.mark.parametrize("k, m", CONFIG_CASES, ids=str)
def test_configuration_model_errors_and_warning(k, m):
    """D30 retired: XGI's algorithm, with its warning and errors."""
    assert _config(hr, k, m) == _config(xgi, k, m)


def test_configuration_model_warns_when_xgi_does():
    assert _config(hr, {0: 1, 1: 1}, 3)[1] == [NOT_REALIZABLE]
    assert _config(hr, {0: 1}, 5) == (
        ("ValueError", "Cannot take a larger sample than population when replace is False"),
        [NOT_REALIZABLE],
    )


def test_configuration_model_leaves_k_as_given():
    """D95: XGI raises the degrees in the caller's dict."""
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        k = {0: 1, 1: 1}
        hr.uniform_configuration_model(k, 3, seed=1)
        assert k == {0: 1, 1: 1}
        xgi.uniform_configuration_model(k, 3, seed=1)
        assert sum(k.values()) == 3


@pytest.mark.parametrize(
    "k, m, ours",
    [
        ({"a": 2.5, "b": 0.5}, 3, "A degree must be a non-negative integer, not 2.5"),
        ({"a": -1, "b": 4}, 3, "A degree must be a non-negative integer, not -1"),
        ({0: 0}, -1, "negative dimensions are not allowed"),
        ({"a": 10**12}, 2, "the degrees sum to 1000000000000 stubs, more than memory holds"),
    ],
    ids=str,
)
def test_configuration_model_refuses_what_xgi_misreads(k, m, ours):
    """D95: a degree that is not a non-negative integer, a negative m, and stubs past memory."""
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        with pytest.raises(ValueError) as e:
            hr.uniform_configuration_model(k, m, seed=1)
        assert str(e.value) == ours
        if max(k.values()) < 10**6:
            if m < 0:
                assert xgi.uniform_configuration_model(dict(k), m, seed=1).num_edges == 0
            else:
                with pytest.raises(ValueError, match="Cannot take a larger sample"):
                    xgi.uniform_configuration_model(dict(k), m, seed=1)
