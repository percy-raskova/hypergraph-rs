"""Growing simplicial complexes (mirrors xgi/generators/growth.py).

XGI's `pseudofractal_simplicial_complex` and `apollonian_complex` add the missing faces of each step by
iterating a Python `set` of tuples of ints, so their simplex ids, and from `n_iter = 2` on their node labels,
follow CPython's set order. No Rust order reproduces it. These two functions are therefore XGI's code, step for
step, on plain Python containers (the same interpreter gives the same set order), and the result is built with
one `_reconstruct_simplicial_complex` call. The Rust crate keeps its own versions, with its own face order.
"""

from itertools import combinations
from inspect import Parameter, signature

import numpy as np

from .._hypergraph_rs_core import (
    _extract_seed,
    _network_geometry_flavor,
    _reconstruct_simplicial_complex,
)

__all__ = [
    "pseudofractal_simplicial_complex",
    "apollonian_complex",
    "network_geometry_flavor",
]


class _Complex:
    """XGI 1.1's `SimplicialComplex` bookkeeping for `add_simplex` and `add_simplices_from` (format 1)."""

    def __init__(self):
        self.nodes = {}  # node -> None, in insertion order
        self.edges = {}  # id -> frozenset, in id order
        self.present = set()  # the member sets of `edges`
        self.uid = 0

    def _add(self, idx, members, order):
        for node in order:
            self.nodes.setdefault(node, None)
        self.edges[idx] = frozenset(members)
        self.present.add(frozenset(members))

    def _add_face(self, members):
        idx = self.uid
        self.uid += 1
        self._add(idx, members, members)

    @staticmethod
    def _subfaces(simplex):
        faces = []
        for n in range(len(simplex), 2, -1):
            faces.extend(combinations(simplex, n - 1))
        return faces

    def _add_faces(self, faces):
        for face in set(faces):
            if not face or frozenset(face) in self.present:
                continue
            self._add_face(face)

    def add_simplex(self, members):
        members = frozenset(members)
        if members in self.present:
            return
        idx = self.uid
        self.uid += 1
        self._add(idx, members, members)
        self._add_faces(self._subfaces(members))

    def add_simplices_from(self, simplices):
        faces = []
        for members in simplices:
            if not members or frozenset(members) in self.present:
                continue
            idx = self.uid
            self.uid += 1
            self._add(idx, members, members)
            faces += self._subfaces(members)
        self._add_faces(faces)

    def of_order(self, order):
        return [m for m in self.edges.values() if len(m) == order + 1]

    def build(self):
        state = {
            "nodes": {node: {} for node in self.nodes},
            "edges": [(idx, list(members), {}) for idx, members in self.edges.items()],
            "net_attr": {},
            "edge_uid": self.uid,
        }
        return _reconstruct_simplicial_complex(state)


def pseudofractal_simplicial_complex(order, n_iter):
    """The pseudofractal simplicial complex of order `order`, XGI's ids and labels included.

    Starting with a single d-simplex (d = `order`), at each iteration a new node is attached to every existing
    (d-1)-simplex, forming a new d-simplex with all its subfaces.

    Raises
    ------
    ValueError
        If `order` is less than 2.
    """
    if order < 2:
        raise ValueError("order must be at least 2.")
    S = _Complex()
    S.add_simplex(tuple(range(order + 1)))
    for _ in range(n_iter):
        subfaces = S.of_order(order - 1)
        max_index = max(S.nodes)
        new_simplices = []
        for subface in subfaces:
            max_index += 1
            new_simplices.append((*subface, max_index))
        S.add_simplices_from(new_simplices)
    return S.build()


def apollonian_complex(order, n_iter):
    """The Apollonian complex of order `order`, XGI's ids and labels included.

    Starting with a single d-simplex (d = `order`), at each iteration a new node is attached to every
    (d-1)-simplex that contains a node added in the previous iteration.

    Raises
    ------
    ValueError
        If `order` is less than 2.
    """
    if order < 2:
        raise ValueError("order must be at least 2.")
    S = _Complex()
    first_simplex = tuple(range(order + 1))
    S.add_simplex(first_simplex)
    new_indices = list(first_simplex)
    for _ in range(n_iter):
        subfaces = [
            subface
            for subface in S.of_order(order - 1)
            if any(new_index in subface for new_index in new_indices)
        ]
        max_index = max(S.nodes)
        new_simplices = []
        new_indices = []
        for subface in subfaces:
            max_index += 1
            new_simplices.append((*subface, max_index))
            new_indices.append(max_index)
        S.add_simplices_from(new_simplices)
    return S.build()


def network_geometry_flavor(order, s, beta, n_iter, energy_distribution=None, seed=None):
    """A Network Geometry with Flavor simplicial complex (Bianconi and Rahmede 2016).

    The model grows a d-simplicial complex (d = `order`) from a single d-simplex: each iteration attaches a new
    node to an existing (d-1)-simplex chosen with probability proportional to
    ``exp(-beta * energy) * (1 + s * n)``, where the energy of a face is the sum of its nodes' energies and
    ``n`` is the number of d-simplices holding it, minus one.

    `energy_distribution` returns one node energy; it takes a `numpy.random.Generator` (reproducible with
    `seed`) or no argument. By default energies are uniform in [0, 10). The same seed gives the same complex in
    this library; the draws are not XGI's. Energies are drawn before the growth, one per node in node order.

    Raises
    ------
    ValueError
        If `order` is less than 1 or `s` is not -1, 0, or 1.
    """
    if order < 1:
        raise ValueError("order must be at least 1.")
    if s not in {-1, 0, 1}:
        raise ValueError("s must be -1, 0, or 1.")
    u = _extract_seed(seed)
    energies = None
    if energy_distribution is not None:
        n_nodes = order + 1 + n_iter
        if _n_required_args(energy_distribution) == 0:
            energies = [float(energy_distribution()) for _ in range(n_nodes)]
        else:
            rng = np.random.default_rng(u)
            energies = [float(energy_distribution(rng)) for _ in range(n_nodes)]
    return _network_geometry_flavor(order, s, beta, n_iter, energies, u)


def _n_required_args(func):
    """Number of positional arguments `func` needs (0 if it cannot be inspected)."""
    try:
        params = signature(func).parameters.values()
    except (TypeError, ValueError):
        return 0
    return sum(
        p.default is Parameter.empty
        and p.kind in (Parameter.POSITIONAL_ONLY, Parameter.POSITIONAL_OR_KEYWORD)
        for p in params
    )
