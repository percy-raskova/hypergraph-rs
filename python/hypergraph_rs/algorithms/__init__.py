"""Algorithms (mirrors xgi/algorithms/__init__.py)."""
from .._deferred import make_deferred

_BOUND = ['clique_eigenvector_centrality', 'clustering_coefficient', 'local_clustering_coefficient', 'two_node_clustering_coefficient', 'edit_simpliciality', 'simplicial_edit_distance', 'face_edit_simpliciality', 'mean_face_edit_distance', 'simplicial_fraction']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 9 binds it

from .properties import (  # noqa: E402
    degree_counts,
    degree_histogram,
    density,
    edge_neighborhood,
    equal,
    incidence_density,
    is_possible_order,
    is_uniform,
    max_edge_order,
    num_edges_order,
    unique_edge_sizes,
)
from . import simpliciality  # noqa: E402,F401  (deep-import target, as xgi.algorithms.simpliciality)
from .assortativity import degree_assortativity, dynamical_assortativity  # noqa: E402
from .centrality import (  # noqa: E402
    h_eigenvector_centrality,
    katz_centrality,
    line_vector_centrality,
    node_edge_centrality,
    uniform_h_eigenvector_centrality,
    z_eigenvector_centrality,
)
from .connected import (  # noqa: E402
    connected_components,
    is_connected,
    largest_connected_component,
    largest_connected_hypergraph,
    node_connected_component,
    number_connected_components,
)
from .shortest_path import shortest_path_length, single_source_shortest_path_length  # noqa: E402

__all__ = ['dynamical_assortativity', 'degree_assortativity', 'clique_eigenvector_centrality', 'h_eigenvector_centrality', 'z_eigenvector_centrality', 'node_edge_centrality', 'line_vector_centrality', 'katz_centrality', 'uniform_h_eigenvector_centrality', 'clustering_coefficient', 'local_clustering_coefficient', 'two_node_clustering_coefficient', 'is_connected', 'connected_components', 'largest_connected_component', 'number_connected_components', 'node_connected_component', 'largest_connected_hypergraph', 'equal', 'num_edges_order', 'max_edge_order', 'is_uniform', 'is_possible_order', 'edge_neighborhood', 'degree_counts', 'degree_histogram', 'unique_edge_sizes', 'density', 'incidence_density', 'single_source_shortest_path_length', 'shortest_path_length', 'edit_simpliciality', 'simplicial_edit_distance', 'face_edit_simpliciality', 'mean_face_edit_distance', 'simplicial_fraction']

# XGI's submodules, at XGI's import paths (``xgi.algorithms.<module>``). Each re-exports the
# names above, so it is imported last.
from . import clustering  # noqa: E402,F401
