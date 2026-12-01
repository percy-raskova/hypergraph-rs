"""Read from and write to edgelists.

XGI parity: ``xgi/readwrite/edgelist.py``, at the same import path. The package binds these names
before it imports this module, so each one here is the object the package exports.
"""

from . import (
    read_edgelist,
    write_edgelist,
    parse_edgelist,
)

__all__ = [
    "read_edgelist",
    "write_edgelist",
    "parse_edgelist",
]


def generate_edgelist(H, delimiter=" "):
    """
    A helper function to generate a hyperedge list from a Hypergraph object.

    XGI parity: ``xgi/readwrite/edgelist.py::generate_edgelist``, a public helper outside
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
        e = H.edges.members(idx)
        yield delimiter.join(map(str, e))
