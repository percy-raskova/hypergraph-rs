"""Differential test of the layouts against the real XGI 1.1 (the test-only oracle).

The layouts are XGI's code over the library's networks, calling networkx where XGI does, so for one seed the
positions are XGI's bit for bit: same keys in the same order, same array types and dtypes, same values. A
`numpy.random.Generator` seed advances by the same draws. The one registered difference is D87: the barycenter
layouts' phantom nodes never take a node's id.
"""

import sys

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
pytest.importorskip("networkx")
import hypergraph_rs as hr  # noqa: E402
from hypergraph_rs.exception import XGIError  # noqa: E402

LIBS = (hr, xgi_real)

NETWORKS = {
    "ints": ("Hypergraph", [[0, 1, 2], [1, 2], [2, 3, 4, 5], [5, 6], [3], [0, 6, 7, 8]]),
    "strings": ("Hypergraph", [["a", "b"], ["b", "c", "d"], ["d", "e"], ["a", "e", "f"]]),
    "edge ids": ("Hypergraph", {"e1": [1, 2, 3], "e2": [3, 4], "x": [4, 5, 1, 6]}),
    "isolated": ("Hypergraph", None),
    "simplicial": ("SimplicialComplex", [[1, 2, 3], [3, 4], [4, 5, 6, 7]]),
}


def _make(lib, key):
    cls, edges = NETWORKS[key]
    if edges is None:
        H = lib.Hypergraph([[1, 2, 3], [3, 4]])
        H.add_nodes_from([10, 11])
        return H
    return getattr(lib, cls)(edges)


def _same_positions(ours, theirs):
    assert list(ours) == list(theirs)
    for k in theirs:
        a, b = np.asarray(ours[k]), np.asarray(theirs[k])
        assert type(ours[k]) is type(theirs[k]), k
        assert a.dtype == b.dtype, k
        assert np.array_equal(a, b), (k, a, b)


def _same_graph(ours, theirs):
    assert list(ours.nodes(data=True)) == list(theirs.nodes(data=True))
    assert list(ours.edges(data=True)) == list(theirs.edges(data=True))


SEEDS = [0, 7, "generator"]


def _seeds(seed):
    """The seed for each library, and a way to read a Generator's state after the call."""
    if seed == "generator":
        return np.random.default_rng(42), np.random.default_rng(42)
    return seed, seed


def _check_generators(a, b):
    if isinstance(a, np.random.Generator):
        assert a.bit_generator.state == b.bit_generator.state


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("center", [None, (1.5, -2.0)])
def test_random_layout(key, seed, center):
    s_ours, s_theirs = _seeds(seed)
    ours = hr.random_layout(_make(hr, key), center=center, seed=s_ours)
    theirs = xgi_real.random_layout(_make(xgi_real, key), center=center, seed=s_theirs)
    _same_positions(ours, theirs)
    _check_generators(s_ours, s_theirs)


@pytest.mark.parametrize("center", [(1,), (1, 2, 3)])
def test_random_layout_refuses_a_center_of_another_dimension(center):
    for lib in LIBS:
        with pytest.raises(ValueError, match="length of center coordinates"):
            lib.random_layout(_make(lib, "ints"), center=center)


SPRING_KWARGS = [{}, {"k": 0.4}, {"iterations": 7, "scale": 2.0}, {"k": 0.2, "center": (1, 1)}]


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kwargs", SPRING_KWARGS)
def test_pairwise_spring_layout(key, seed, kwargs):
    s_ours, s_theirs = _seeds(seed)
    ours = hr.pairwise_spring_layout(_make(hr, key), seed=s_ours, **kwargs)
    theirs = xgi_real.pairwise_spring_layout(_make(xgi_real, key), seed=s_theirs, **kwargs)
    _same_positions(ours, theirs)
    _check_generators(s_ours, s_theirs)


@pytest.mark.parametrize("name", ["barycenter_spring_layout", "weighted_barycenter_spring_layout"])
@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kwargs", SPRING_KWARGS)
def test_barycenter_spring_layouts(name, key, seed, kwargs):
    s_ours, s_theirs = _seeds(seed)
    ours, G_ours = getattr(hr, name)(
        _make(hr, key), return_phantom_graph=True, seed=s_ours, **kwargs
    )
    theirs, G_theirs = getattr(xgi_real, name)(
        _make(xgi_real, key), return_phantom_graph=True, seed=s_theirs, **kwargs
    )
    _same_positions(ours, theirs)
    _same_graph(G_ours, G_theirs)
    _check_generators(s_ours, s_theirs)
    s_ours, s_theirs = _seeds(seed)
    _same_positions(
        getattr(hr, name)(_make(hr, key), seed=s_ours, **kwargs),
        getattr(xgi_real, name)(_make(xgi_real, key), seed=s_theirs, **kwargs),
    )


@pytest.mark.parametrize("key", list(NETWORKS))
@pytest.mark.parametrize("kwargs", [{}, {"scale": 3.0}, {"center": (2, 0), "weight": None}])
def test_barycenter_kamada_kawai_layout(key, kwargs):
    ours, G_ours = hr.barycenter_kamada_kawai_layout(
        _make(hr, key), return_phantom_graph=True, **kwargs
    )
    theirs, G_theirs = xgi_real.barycenter_kamada_kawai_layout(
        _make(xgi_real, key), return_phantom_graph=True, **kwargs
    )
    _same_positions(ours, theirs)
    _same_graph(G_ours, G_theirs)


@pytest.mark.parametrize("key", [k for k in NETWORKS if k != "simplicial"])
@pytest.mark.parametrize("seed", SEEDS)
@pytest.mark.parametrize("kwargs", SPRING_KWARGS)
def test_bipartite_spring_layout(key, seed, kwargs):
    s_ours, s_theirs = _seeds(seed)
    nodes, edges = hr.bipartite_spring_layout(_make(hr, key), seed=s_ours, **kwargs)
    t_nodes, t_edges = xgi_real.bipartite_spring_layout(
        _make(xgi_real, key), seed=s_theirs, **kwargs
    )
    _same_positions(nodes, t_nodes)
    _same_positions(edges, t_edges)
    _check_generators(s_ours, s_theirs)


def test_bipartite_spring_layout_depends_on_the_seed():
    """D21 is retired: the layout is force-directed, so two seeds give two layouts."""
    H = _make(hr, "ints")
    a, _ = hr.bipartite_spring_layout(H, seed=0)
    b, _ = hr.bipartite_spring_layout(H, seed=1)
    assert not np.allclose(list(a.values()), list(b.values()))


@pytest.mark.parametrize("key", list(NETWORKS) + ["empty", "single"])
@pytest.mark.parametrize("center", [None, [1.0, 2.0], np.array([-1, 3])])
@pytest.mark.parametrize("radius", [None, 2.5])
def test_circular_layout(key, center, radius):
    def make(lib):
        if key == "empty":
            return lib.Hypergraph()
        if key == "single":
            H = lib.Hypergraph()
            H.add_node("only")
            return H
        return _make(lib, key)

    ours = hr.circular_layout(make(hr), center=center, radius=radius)
    theirs = xgi_real.circular_layout(make(xgi_real), center=center, radius=radius)
    if key == "single" and center is not None:
        # XGI returns the center object itself.
        assert ours["only"] is center and theirs["only"] is center
    else:
        _same_positions(ours, theirs)


@pytest.mark.parametrize("key", list(NETWORKS) + ["empty", "single"])
@pytest.mark.parametrize("center", [None, [1.0, 2.0]])
@pytest.mark.parametrize("resolution", [0.35, 1.2])
@pytest.mark.parametrize("equidistant", [False, True])
def test_spiral_layout(key, center, resolution, equidistant):
    def make(lib):
        if key == "empty":
            return lib.Hypergraph()
        if key == "single":
            H = lib.Hypergraph()
            H.add_node("only")
            return H
        return _make(lib, key)

    ours = hr.spiral_layout(make(hr), center=center, resolution=resolution, equidistant=equidistant)
    theirs = xgi_real.spiral_layout(
        make(xgi_real), center=center, resolution=resolution, equidistant=equidistant
    )
    _same_positions(ours, theirs)


@pytest.mark.parametrize("theta", [0, 30, 1.1])
@pytest.mark.parametrize("degrees", [True, False])
def test_pca_transform(theta, degrees):
    pos = xgi_real.pairwise_spring_layout(_make(xgi_real, "ints"), seed=3)
    _same_positions(
        hr.pca_transform(dict(pos), theta=theta, degrees=degrees),
        xgi_real.pca_transform(dict(pos), theta=theta, degrees=degrees),
    )


@pytest.mark.parametrize("key", list(NETWORKS) + ["directed"])
def test_edge_positions_from_barycenters(key):
    def make(lib):
        if key == "directed":
            return lib.DiHypergraph([([1, 2], [3]), ([3], [4, 5]), ([5, 1], [2])])
        return _make(lib, key)

    G = make(xgi_real)
    node_pos = {n: np.array([0.5 * i, (-1.0) ** i * i]) for i, n in enumerate(G.nodes)}
    _same_positions(
        hr.edge_positions_from_barycenters(make(hr), node_pos),
        xgi_real.edge_positions_from_barycenters(G, node_pos),
    )


def test_a_generator_seed_advances_as_in_xgi():
    """XGI draws one int from a Generator for networkx; the same Generator used twice gives two layouts."""
    g_ours, g_theirs = np.random.default_rng(1), np.random.default_rng(1)
    H, G = _make(hr, "ints"), _make(xgi_real, "ints")
    first = hr.barycenter_spring_layout(H, seed=g_ours)
    second = hr.barycenter_spring_layout(H, seed=g_ours)
    assert not np.allclose(list(first.values()), list(second.values()))
    _same_positions(first, xgi_real.barycenter_spring_layout(G, seed=g_theirs))
    _same_positions(second, xgi_real.barycenter_spring_layout(G, seed=g_theirs))


# D87: the phantom nodes never take a node's id.

COLLIDING = {
    "numpy ints": [[np.int64(0), np.int64(1), np.int64(2)], [np.int64(1), np.int64(3)]],
    "floats": [[0.0, 1.5, 2.5], [1.5, 3.5]],
    "float above the ints": [[0, 1, 2.0], [1, 3.0]],
}


@pytest.mark.parametrize("key", list(COLLIDING))
def test_phantom_nodes_keep_their_own_ids(key):
    from hypergraph_rs.drawing.layout import _augmented_projection
    from xgi.drawing.layout import _augmented_projection as theirs

    H = hr.Hypergraph(COLLIDING[key])
    G = _augmented_projection(H)
    real = [n for n, kind in G.nodes(data="bipartite") if kind == "node"]
    phantom = [n for n, kind in G.nodes(data="bipartite") if kind == "hyperedge"]
    assert real == list(H.nodes)
    assert len(phantom) == H.num_edges
    assert G.number_of_nodes() == H.num_nodes + H.num_edges
    assert nx_selfloops(G) == 0
    assert G.number_of_edges() == sum(len(e) for e in H.edges.members().values())
    # XGI merges a node with a phantom node.
    T = theirs(xgi_real.Hypergraph(COLLIDING[key]))
    assert T.number_of_nodes() < H.num_nodes + H.num_edges


def nx_selfloops(G):
    import networkx as nx

    return nx.number_of_selfloops(G)


def test_without_collisions_the_projection_is_xgi_s():
    from hypergraph_rs.drawing.layout import _augmented_projection
    from xgi.drawing.layout import _augmented_projection as theirs

    for key in NETWORKS:
        if NETWORKS[key][0] != "Hypergraph":
            continue
        for weighted in (False, True):
            _same_graph(
                _augmented_projection(_make(hr, key), weighted=weighted),
                theirs(_make(xgi_real, key), weighted=weighted),
            )


def test_the_networkx_layouts_name_networkx_when_it_is_missing(monkeypatch):
    monkeypatch.setitem(sys.modules, "networkx", None)
    H = _make(hr, "ints")
    for f in (
        hr.pairwise_spring_layout,
        hr.barycenter_spring_layout,
        hr.weighted_barycenter_spring_layout,
        hr.barycenter_kamada_kawai_layout,
    ):
        with pytest.raises(XGIError, match="networkx"):
            f(H)
    # The numpy-only layouts still work.
    assert len(hr.random_layout(H, seed=1)) == H.num_nodes
    assert len(hr.circular_layout(H)) == H.num_nodes
    assert len(hr.spiral_layout(H)) == H.num_nodes
