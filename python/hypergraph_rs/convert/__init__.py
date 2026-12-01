"""Convert (mirrors xgi/convert/__init__.py)."""
from .._deferred import make_deferred

_BOUND = ['from_bipartite_edgelist', 'to_bipartite_edgelist', 'from_bipartite_graph', 'to_bipartite_graph', 'to_graph', 'from_hyperedge_dict', 'to_hyperedge_dict', 'from_hyperedge_list', 'to_hyperedge_list']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 12 binds it

from .hif_dict import from_hif_dict, to_hif_dict  # noqa: E402
from .encapsulation_dag import empirical_subsets_filter, to_encapsulation_dag  # noqa: E402
from .higher_order_network import (  # noqa: E402
    cut_to_order,
    to_dihypergraph,
    to_hypergraph,
    to_simplicial_complex,
)
from .incidence import from_incidence_matrix, to_incidence_matrix  # noqa: E402
from .line_graph import to_line_graph  # noqa: E402
from .pandas import (  # noqa: E402
    from_bipartite_pandas_dataframe,
    to_bipartite_pandas_dataframe,
)
from .simplex import from_max_simplices, from_simplex_dict, k_skeleton  # noqa: E402

__all__ = ['from_bipartite_edgelist', 'to_bipartite_edgelist', 'from_bipartite_graph', 'to_bipartite_graph', 'to_encapsulation_dag', 'empirical_subsets_filter', 'to_graph', 'to_hif_dict', 'from_hif_dict', 'to_hypergraph', 'to_dihypergraph', 'to_simplicial_complex', 'cut_to_order', 'from_hyperedge_dict', 'to_hyperedge_dict', 'from_hyperedge_list', 'to_hyperedge_list', 'from_incidence_matrix', 'to_incidence_matrix', 'to_line_graph', 'from_bipartite_pandas_dataframe', 'to_bipartite_pandas_dataframe', 'from_simplex_dict', 'from_max_simplices', 'k_skeleton']

# XGI's submodules, at XGI's import paths (``xgi.convert.<module>``). Each re-exports the
# names above, so it is imported last.
from . import bipartite_edges, bipartite_graph, graph, hyperedges  # noqa: E402,F401
