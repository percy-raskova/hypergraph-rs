"""Read from and write to bipartite formats.

XGI parity: ``xgi/readwrite/bipartite.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    read_bipartite_edgelist,
    write_bipartite_edgelist,
    parse_bipartite_edgelist,
)

__all__ = [
    "read_bipartite_edgelist",
    "write_bipartite_edgelist",
    "parse_bipartite_edgelist",
]


def generate_bipartite_edgelist(H, delimiter=" "):
    """
    A helper function to generate a bipartite edge list from a Hypergraph object.

    XGI parity: ``xgi/readwrite/bipartite.py::generate_bipartite_edgelist``, a public helper outside
    ``__all__``, ported as is.

    Parameters
    ----------
    H: Hypergraph object
        The hypergraph of interest
    delimiter: char, default: space (" ")
        Specifies the delimiter between hyperedge members

    Yields
    -------
    iterator of strings
        Each entry is a line for the file to write.
    """
    for idx in H.edges:
        for node in H.edges.members(idx):
            yield delimiter.join(map(str, [node, idx]))
