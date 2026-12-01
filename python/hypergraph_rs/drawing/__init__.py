"""Drawing (mirrors xgi/drawing/__init__.py).

The layouts (``layout.py``) and the matplotlib drawing functions (``draw.py``, ``draw_utils.py``) are XGI's
code over the library's networks. matplotlib is optional (``pip install 'hypergraph-rs[mpl]'``, which brings
networkx for the default layouts too): without it the package imports, the layouts work, and each drawing
function raises ``ImportError`` naming the extra when it is called. The force-directed layouts need networkx
(``pip install 'hypergraph-rs[networkx]'``), as in XGI. For a picture without matplotlib, ``H.render()``
gives the library's own scene graph.
"""

from .layout import (
    barycenter_kamada_kawai_layout,
    barycenter_spring_layout,
    bipartite_spring_layout,
    circular_layout,
    edge_positions_from_barycenters,
    pairwise_spring_layout,
    pca_transform,
    random_layout,
    spiral_layout,
    weighted_barycenter_spring_layout,
)

_DRAW = [
    "draw",
    "draw_nodes",
    "draw_hyperedges",
    "draw_simplices",
    "draw_node_labels",
    "draw_hyperedge_labels",
    "draw_multilayer",
    "draw_bipartite",
    "draw_undirected_dyads",
    "draw_directed_dyads",
]

try:
    import matplotlib  # noqa: F401

    HAS_MPL = True
except ImportError:
    HAS_MPL = False


def _requires_mpl(name):
    def missing(*args, **kwargs):
        raise ImportError(
            f"{name} draws with matplotlib, an optional extra: `pip install 'hypergraph-rs[mpl]'`. "
            "For a picture without matplotlib, use `H.render()` for a scene graph."
        )

    missing.__name__ = missing.__qualname__ = name
    return missing


if HAS_MPL:
    # XGI's submodules, at XGI's import paths. XGI's package star-imports ``draw.py``, so
    # ``xgi.drawing.draw`` is the function, not the module; the star import below rebinds it so.
    from . import draw_utils  # noqa: F401
    from .draw import *  # noqa: F401,F403
else:
    for _name in _DRAW:
        globals()[_name] = _requires_mpl(_name)
    del _name

__all__ = [
    "random_layout",
    "pairwise_spring_layout",
    "barycenter_spring_layout",
    "weighted_barycenter_spring_layout",
    "pca_transform",
    "circular_layout",
    "spiral_layout",
    "barycenter_kamada_kawai_layout",
    "bipartite_spring_layout",
    "edge_positions_from_barycenters",
] + _DRAW
