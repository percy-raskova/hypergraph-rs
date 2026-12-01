"""Generators (mirrors xgi/generators/__init__.py)."""
from .._deferred import make_deferred
from . import growth, lattice
from .growth import apollonian_complex, network_geometry_flavor, pseudofractal_simplicial_complex

_BOUND = ['empty_hypergraph', 'trivial_hypergraph', 'complete_hypergraph', 'star_clique', 'sunflower', 'complement', 'ring_lattice', 'watts_strogatz_hypergraph', 'random_hypergraph', 'fast_random_hypergraph', 'chung_lu_hypergraph', 'random_simplicial_complex', 'uniform_configuration_model', 'uniform_erdos_renyi_model', 'simplicial_chung_lu_hypergraph', 'random_nested_hypergraph']
for _n in _BOUND:
    try:
        globals()[_n] = getattr(__import__("hypergraph_rs._hypergraph_rs_core", fromlist=[_n]), _n)
    except (ImportError, AttributeError):
        globals()[_n] = make_deferred(_n)  # until Task 10 binds it

from .classic import empty_dihypergraph, empty_simplicial_complex  # noqa: E402

from .randomizing import node_swap, shuffle_hyperedges  # noqa: E402
from .random import degree_corrected_stochastic_block_model_hypergraph  # noqa: E402
from .simplicial_complexes import (  # noqa: E402
    flag_complex,
    flag_complex_d2,
    random_flag_complex,
    random_flag_complex_d2,
)
from .uniform import uniform_planted_partition_model, uniform_stochastic_block_model  # noqa: E402

__all__ = [
    "empty_hypergraph",
    "empty_simplicial_complex",
    "empty_dihypergraph",
    "trivial_hypergraph",
    "complete_hypergraph",
    "star_clique",
    "sunflower",
    "complement",
    "ring_lattice",
    "watts_strogatz_hypergraph",
    "random_hypergraph",
    "fast_random_hypergraph",
    "chung_lu_hypergraph",
    "simplicial_chung_lu_hypergraph",
    "degree_corrected_stochastic_block_model_hypergraph",
    "random_nested_hypergraph",
    "node_swap",
    "shuffle_hyperedges",
    "flag_complex",
    "flag_complex_d2",
    "random_flag_complex",
    "random_flag_complex_d2",
    "random_simplicial_complex",
    "uniform_configuration_model",
    "uniform_erdos_renyi_model",
    "uniform_stochastic_block_model",
    "uniform_planted_partition_model",
    "pseudofractal_simplicial_complex",
    "apollonian_complex",
    "network_geometry_flavor",
]

# XGI's submodules, at XGI's import paths (``xgi.generators.<module>``). Each re-exports the
# names above, so it is imported last.
from . import simple  # noqa: E402,F401
