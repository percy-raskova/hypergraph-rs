"""Simpliciality (mirrors xgi/algorithms/simpliciality.py).

The five measures are the library's own, in Rust (``crates/hypergraph-rs/src/algorithms/
simpliciality.rs``): they count subfaces instead of looking up every one, so they are exact for
edges of any size, where XGI's enumeration does not finish past about 30 nodes, and they agree
with XGI's results bit for bit wherever XGI finishes (except the one difference D86 registers).

The private helpers below are XGI's own code, ported as is, for code and tests that import them
from this module (``_is_simplex``, ``_count_missing_subfaces`` and the rest, over a ``Trie``).
They enumerate subfaces as XGI does.
"""

from itertools import chain, combinations

from .._hypergraph_rs_core import (
    edit_simpliciality,
    face_edit_simpliciality,
    mean_face_edit_distance,
    simplicial_edit_distance,
    simplicial_fraction,
)
from ..utils.trie import Trie

__all__ = [
    "edit_simpliciality",
    "simplicial_edit_distance",
    "face_edit_simpliciality",
    "mean_face_edit_distance",
    "simplicial_fraction",
]


#### Helper functions
def _powerset(iterable, min_size=1, max_size=None):
    """Generates a modified powerset.

    User can specify the maximum and minimum size
    of the sets in the powerset.

    Parameters
    ----------
    iterable : iterable
        The set for which to compute the powerset.
    min_size: int, default: 1
        The minimum hyperedge size to include when
        calculating whether a hyperedge is a simplex
        by counting subfaces.
    max_size : int, default: None.
        The maximum size to include when computing
        the power set. When max_size=None, it generates
        the powerset including the edge itself.

    Returns
    -------
    itertools.chain
        a generator of the sets in the powerset.
    """
    s = iterable
    if max_size is None:
        max_size = len(s)

    return chain.from_iterable(
        combinations(s, r) for r in range(min_size, max_size + 1)
    )


def _count_missing_subfaces(t, face, min_size=1):
    """Computing the edit distance for a single face.

    Parameters
    ----------
    t : Trie
        The trie representing the hypergraph
    face : iterable
        The edge for which to find the edit distance
    min_size: int, default: 1
        The minimum hyperedge size to include when
        calculating whether a hyperedge is a simplex
        by counting subfaces.

    Returns
    -------
    int
        The edit distance
    """
    sub_edges = list(_powerset(face, min_size=min_size, max_size=len(face) - 1))
    count = 0
    for e in sub_edges:
        if not t.search(e):
            count += 1
    return count


def _missing_subfaces(t, face, min_size=1):
    """Computing the edit distance for a single face.

    Parameters
    ----------
    t : Trie
        The trie representing the hypergraph
    face : iterable
        The edge for which to find the edit distance
    min_size: int, default: 1
        The minimum hyperedge size to include when
        calculating whether a hyperedge is a simplex
        by counting subfaces.

    Returns
    -------
    int
        The edit distance
    """
    sub_edges = list(_powerset(face, min_size=min_size, max_size=len(face) - 1))
    ms = set()
    for e in sub_edges:
        if not t.search(e):
            ms.add(frozenset(e))
    return ms


def _max_number_of_subfaces(min_size, max_size):
    from scipy.special import comb

    d = 2**max_size - 2  # subtract 2 for the face itself and the empty set
    for i in range(1, min_size):
        d -= comb(max_size, i, exact=True)
    return int(d)


def _potential_simplices(H, min_size=2, exclude_min_size=True):
    # record total number of hyperedges that are potential simplices
    return len(H.edges.filterby("size", min_size + exclude_min_size, "geq"))


def _count_simplices(H, min_size=2, exclude_min_size=True):
    # build trie data structure
    t = Trie()
    all_edges = H.edges.members(dtype=list)
    t.build_trie(all_edges)

    edges = H.edges.filterby("size", min_size + exclude_min_size, "geq").members(
        dtype=list
    )

    # for each hyperedge, determine if it's a simplex
    count = 0
    # The following loop is embarassingly parallel, so parallelize to increase speed would be good
    for e in edges:
        if _is_simplex(t, e, min_size):
            count += 1
    return count


def _is_simplex(t, edge, min_size=2):
    for e in _powerset(edge, min_size):
        if not t.search(e):
            return False
    return True
