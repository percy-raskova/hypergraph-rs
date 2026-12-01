"""Differential test of the matplotlib drawing functions against the real XGI 1.1 (the test-only oracle).

The drawing functions are XGI's ``drawing/draw.py`` and ``draw_utils.py`` over the library's networks,
layouts and stats. Given the same positions, each one puts the same artists on the axes as XGI: the same
kinds, z-orders, offsets, paths, colors, widths, sizes, texts and axis limits, and it returns the same
structure. The default positions come from the layouts, which are XGI's for a seed, so they are passed in.
"""

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
pytest.importorskip("networkx")
plt = pytest.importorskip("matplotlib.pyplot")
import hypergraph_rs as hr  # noqa: E402

EDGES = [[1, 2, 3], [3, 4, 5], [4, 6], [6, 7, 8, 9], [1, 9], [2, 5, 7], [10]]
DIEDGES = [([1, 2], [3]), ([3, 4], [5, 6]), ([6], [1, 7]), ([2, 7], [4])]


def _network(lib, kind):
    if kind == "hypergraph":
        H = lib.Hypergraph(EDGES)
        H.add_node(11)
        return H
    if kind == "simplicial":
        return lib.SimplicialComplex([[1, 2, 3], [3, 4, 5], [4, 6], [6, 7, 8]])
    if kind == "directed":
        return lib.DiHypergraph(DIEDGES)
    raise ValueError(kind)


def _pos(lib, H, kind):
    if kind == "directed":
        return lib.bipartite_spring_layout(H, seed=3)
    return lib.barycenter_spring_layout(H, seed=3)


def _artist_3d(a):
    """A 3D collection by its 3D data: its projected paths and 2D colors follow the view.

    matplotlib pads ragged polygons into one ``np.empty`` array and marks the padding in
    ``_invalid_vertices``; the padding is uninitialized memory, so only the real vertices are compared.
    The same padding feeds matplotlib's automatic z limits, which are therefore not compared either.
    """
    out = [type(a).__name__, a.get_zorder(), ("alpha", a.get_alpha()), ("linewidth", _plain(a.get_linewidth()))]
    if hasattr(a, "_faces"):
        faces = np.asarray(a._faces, dtype=float)
        invalid = np.broadcast_to(np.asarray(a._invalid_vertices, dtype=bool), faces.shape[:2])
        out.append(("_faces", [_plain(face[~mask]) for face, mask in zip(faces, invalid)]))
    for attr in ("_segments3d", "_facecolor3d", "_edgecolor3d"):
        if hasattr(a, attr):
            out.append((attr, _plain(np.asarray(getattr(a, attr), dtype=float))))
    array = a.get_array()
    out.append(("array", None if array is None else _plain(np.asarray(array))))
    return out


def _artist(a):
    if hasattr(a, "do_3d_projection"):
        return _artist_3d(a)
    out = [type(a).__name__, a.get_zorder()]
    for getter in (
        "get_offsets",
        "get_facecolor",
        "get_edgecolor",
        "get_linewidth",
        "get_sizes",
        "get_linestyle",
        "get_alpha",
        "get_text",
        "get_position",
        "get_fontsize",
        "get_color",
        "get_verts",
        "get_xydata",
    ):
        if hasattr(a, getter):
            try:
                value = getattr(a, getter)()
            except Exception as e:  # noqa: BLE001 - a getter that refuses is part of the record
                value = type(e).__name__
            out.append((getter, _plain(value)))
    if hasattr(a, "get_paths"):
        out.append(("paths", [_plain(p.vertices) for p in a.get_paths()]))
    return out


def _plain(value):
    if isinstance(value, np.ndarray):
        return ("array", value.dtype.str, value.shape, value.round(12).tolist())
    if isinstance(value, (list, tuple)):
        return [_plain(v) for v in value]
    return value


def _axes(ax):
    record = [
        ("xlim", _plain(np.asarray(ax.get_xlim()))),
        ("ylim", _plain(np.asarray(ax.get_ylim()))),
        ("collections", [_artist(c) for c in ax.collections]),
        ("patches", [_artist(p) for p in ax.patches]),
        ("lines", [_artist(line) for line in ax.lines]),
        ("texts", [_artist(t) for t in ax.texts]),
    ]
    return record


def _shape(result):
    """The structure a function returns: the Axes, collections and dicts, by type."""
    if isinstance(result, (tuple, list)):
        return [type(result).__name__, [_shape(r) for r in result]]
    if isinstance(result, dict):
        return ["dict", sorted(map(repr, result))]
    return type(result).__name__


def _run(lib, fname, kind, kwargs, projection=None):
    H = _network(lib, kind)
    pos = _pos(lib, H, kind)
    fig = plt.figure()
    ax = fig.add_subplot(projection=projection)
    kw = dict(kwargs)
    for key, value in kw.items():
        if callable(value):
            kw[key] = value(H)
    try:
        result = getattr(lib, fname)(H, pos=pos, ax=ax, **kw)
    except Exception as e:  # noqa: BLE001 - the error itself is compared
        plt.close(fig)
        return ("raises", type(e).__name__, str(e))
    out = (_shape(result), _axes(ax))
    plt.close(fig)
    return out


CASES = [
    ("draw", "hypergraph", {}),
    ("draw", "hypergraph", {"hull": True}),
    ("draw", "hypergraph", {"node_labels": True, "hyperedge_labels": True}),
    (
        "draw",
        "hypergraph",
        {"node_fc": lambda H: H.nodes.degree, "edge_fc": lambda H: H.edges.size, "node_size": lambda H: H.nodes.degree},
    ),
    ("draw", "hypergraph", {"node_fc": "red", "edge_fc": "blue", "alpha": 0.3, "dyad_color": "green"}),
    ("draw", "hypergraph", {"rescale_sizes": False, "node_lw": 2, "dyad_lw": 3}),
    ("draw", "simplicial", {}),
    ("draw", "simplicial", {"hull": True}),
    ("draw", "directed", {}),
    ("draw_nodes", "hypergraph", {}),
    ("draw_nodes", "hypergraph", {"node_fc": lambda H: H.nodes.degree, "node_fc_cmap": "viridis"}),
    ("draw_nodes", "hypergraph", {"node_size": lambda H: H.nodes.degree, "node_lw": lambda H: H.nodes.degree}),
    ("draw_hyperedges", "hypergraph", {}),
    ("draw_hyperedges", "hypergraph", {"edge_fc": lambda H: H.edges.size, "edge_ec": "black"}),
    ("draw_hyperedges", "hypergraph", {"dyad_color": lambda H: H.edges.size, "dyad_lw": lambda H: H.edges.size}),
    ("draw_hyperedges", "hypergraph", {"max_order": 2, "hull": True}),
    ("draw_simplices", "simplicial", {}),
    ("draw_undirected_dyads", "hypergraph", {}),
    ("draw_undirected_dyads", "hypergraph", {"max_order": 1, "dyad_color": "red"}),
    ("draw_bipartite", "hypergraph", {}),
    ("draw_bipartite", "directed", {}),
    ("draw_bipartite", "directed", {"edge_marker_fc": "red", "arrowsize": 20}),
    ("draw_directed_dyads", "directed", {}),
]


@pytest.mark.parametrize("fname, kind, kwargs", CASES)
def test_drawing_is_xgis(fname, kind, kwargs):
    ours = _run(hr, fname, kind, kwargs)
    theirs = _run(xgi_real, fname, kind, kwargs)
    assert ours == theirs


@pytest.mark.parametrize("kwargs", [{}, {"conn_lines": False}, {"sep": 2, "h_angle": 20, "v_angle": 30}])
def test_draw_multilayer_is_xgis(kwargs):
    ours = _run(hr, "draw_multilayer", "hypergraph", kwargs, projection="3d")
    theirs = _run(xgi_real, "draw_multilayer", "hypergraph", kwargs, projection="3d")
    assert ours == theirs


def test_draw_multilayer_makes_its_own_3d_axes():
    def run(lib):
        H = _network(lib, "hypergraph")
        ax, _ = lib.draw_multilayer(H, pos=_pos(lib, H, "hypergraph"))
        out = _axes(ax)
        plt.close("all")
        return out

    assert run(hr) == run(xgi_real)


@pytest.mark.parametrize("fname", ["draw_node_labels", "draw_hyperedge_labels"])
@pytest.mark.parametrize("labels", [True, "ids"])
def test_labels_are_xgis(fname, labels):
    def run(lib):
        H = _network(lib, "hypergraph")
        pos = _pos(lib, H, "hypergraph")
        fig, ax = plt.subplots()
        lab = labels
        if labels == "ids":
            ids = H.nodes if fname == "draw_node_labels" else H.edges
            lab = {i: f"<{i}>" for i in ids}
        kw = {"node_labels": lab} if fname == "draw_node_labels" else {"hyperedge_labels": lab}
        result = getattr(lib, fname)(H, pos, ax_nodes=ax, **kw) if fname == "draw_node_labels" else getattr(
            lib, fname
        )(H, pos, ax_edges=ax, **kw)
        out = (sorted(map(repr, result)), _axes(ax))
        plt.close(fig)
        return out

    assert run(hr) == run(xgi_real)


@pytest.mark.parametrize(
    "fname, kind, kwargs",
    [
        ("draw", "hypergraph", {"node_fc": "notacolor"}),
        ("draw", "hypergraph", {"bogus": 1}),
        ("draw_simplices", "hypergraph", {}),
        ("draw_directed_dyads", "hypergraph", {}),
        ("draw_hyperedges", "hypergraph", {"edge_fc": [1, 2]}),
    ],
)
def test_errors_are_xgis(fname, kind, kwargs):
    ours = _run(hr, fname, kind, kwargs)
    theirs = _run(xgi_real, fname, kind, kwargs)
    assert ours == theirs
    assert ours[0] == "raises"
