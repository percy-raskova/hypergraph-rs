"""The live internal mappings of a network: ``H._node``, ``H._edge``, ``H._node_attr`` and ``H._edge_attr``.

XGI keeps a network in four ``IDDict``\\ s and its code, and code written against it, reads them directly:
``H._edge[e]`` is the fastest way to an edge's members. The library keeps the network in its Rust core, so
each of these is a mapping over the network rather than a dict of its own: a lookup reads one node or edge,
iteration follows ``H.nodes`` or ``H.edges``, and a write goes through the network's own methods, so the
network stays consistent where a write to XGI's dicts can leave it inconsistent (D27). A lookup, an
assignment and a deletion raise ``IDDict``'s errors: ``IDNotFound("ID x not found")`` for a missing id,
``XGIError("None cannot be a node or edge")`` and ``TypeError("ID x not a valid type")`` for an id XGI
refuses.

- ``_edge[e]`` is ``e``'s members, a new set (a frozenset in a ``SimplicialComplex``, and
  ``{"in": tail, "out": head}`` in a ``DiHypergraph``). ``_edge[e] = members`` adds the edge ``e``, or
  gives the edge ``e`` those members, keeping its place and attributes; ``del _edge[e]`` removes it.
- ``_node[n]`` is the edges ``n`` belongs to (``{"in": ..., "out": ...}`` in a ``DiHypergraph``).
  ``_node[n] = edges`` adds the node ``n`` and makes it a member of those edges and no others;
  ``del _node[n]`` removes it.
- ``_node_attr[n]`` and ``_edge_attr[e]`` are the attribute dicts themselves; assigning a dict makes it the
  attribute dict. Attributes go with their node or edge, so deleting one raises ``TypeError``.

A copy (``copy()``, ``dict(...)``, ``copy.copy``, pickling) is a plain dict, as ``IDDict.copy()`` is, and
``items()`` and ``values()`` iterate one: each is built in one call into the network.
"""

from collections.abc import Mapping, MutableMapping

from ..exception import XGIError

__all__ = ["plain", "NetworkDict", "NodeDict", "EdgeDict", "NodeAttrDict", "EdgeAttrDict"]


def _directed_class(net):
    from .. import DiHypergraph

    return isinstance(net, DiHypergraph)


def _is_complex(net):
    from .. import SimplicialComplex

    return isinstance(net, SimplicialComplex)


def _admit(key):
    """``IDDict.__setitem__``'s checks on an id."""
    if key is None:
        raise XGIError("None cannot be a node or edge")
    try:
        hash(key)
    except TypeError as e:
        raise TypeError(f"ID {key} not a valid type") from e


def _members(value):
    """The members given for an edge, as a set; ``None`` is refused before anything changes."""
    members = set(value)
    if None in members:
        raise XGIError("None cannot be a node or edge")
    return members


def plain(obj):
    """``obj`` as XGI sees it where it asks ``isinstance(obj, dict)``: a network's internal mapping as a
    plain dict (XGI's are dicts), anything else as it is."""
    return dict(obj.items()) if isinstance(obj, NetworkDict) else obj


class NetworkDict(MutableMapping):
    """The base of the four mappings. ``_whole`` names the network's method that builds the whole mapping
    at once, in Rust, for ``copy()``, ``items()``, ``values()`` and comparison."""

    __slots__ = ("_net",)
    _whole = None

    def __init__(self, net):
        self._net = net

    def copy(self):
        return getattr(self._net, self._whole)()

    def items(self):
        return self.copy().items()

    def values(self):
        return self.copy().values()

    def __eq__(self, other):
        if isinstance(other, NetworkDict):
            other = other.copy()
        return self.copy() == other if isinstance(other, Mapping) else NotImplemented

    __hash__ = None

    def __repr__(self):
        return repr(self.copy())

    def __add__(self, other):
        d = other.copy()
        d.update(self)
        return d

    def __reduce__(self):
        return (dict, (self.copy(),))


class _NodeKeyed(NetworkDict):
    __slots__ = ()

    def __iter__(self):
        return iter(self._net.nodes)

    def __len__(self):
        return self._net.num_nodes

    def __contains__(self, n):
        return n in self._net.nodes


class _EdgeKeyed(NetworkDict):
    __slots__ = ()

    def __iter__(self):
        return iter(self._net.edges)

    def __len__(self):
        return self._net.num_edges

    def __contains__(self, e):
        return e in self._net.edges


class EdgeDict(_EdgeKeyed):
    """``H._edge``: each edge's members."""

    __slots__ = ()
    _whole = "_edge_dict"

    def __getitem__(self, e):
        return self._net._edge_item(e)

    def __setitem__(self, e, value):
        _admit(e)
        net = self._net
        if _directed_class(net):
            tail, head = _members(value["in"]), _members(value["out"])
            if e not in self:
                net.add_edge((tail, head), idx=e)
                return
            old = net._edge_item(e)
            for n in tail - old["in"]:
                net.add_node_to_edge(e, n, "in")
            for n in head - old["out"]:
                net.add_node_to_edge(e, n, "out")
            for n in old["in"] - tail:
                net.remove_node_from_edge(e, n, "in", remove_empty=False)
            for n in old["out"] - head:
                net.remove_node_from_edge(e, n, "out", remove_empty=False)
            return
        members = _members(value)
        if _is_complex(net):
            if e not in self:
                net.add_simplex(members, idx=e)
            elif members != set(net._edge_item(e)):
                raise XGIError(f"The members of simplex {e} cannot be changed in a SimplicialComplex.")
            return
        if e not in self:
            net.add_edge(members, idx=e)
            return
        old = net._edge_item(e)
        for n in members - old:
            net.add_node_to_edge(e, n)
        for n in old - members:
            net.remove_node_from_edge(e, n, remove_empty=False)

    def __delitem__(self, e):
        net = self._net
        net._edge_item(e)  # IDDict's errors for a missing or unhashable id
        if _is_complex(net):
            net.remove_simplex_id(e)
        else:
            net.remove_edge(e)


class NodeDict(_NodeKeyed):
    """``H._node``: the edges each node belongs to."""

    __slots__ = ()
    _whole = "_node_dict"

    def __getitem__(self, n):
        return self._net._node_item(n)

    def __setitem__(self, n, value):
        _admit(n)
        net = self._net
        if _directed_class(net):
            heads, tails = set(value["in"]), set(value["out"])
            old = net._node_item(n) if n in self else {"in": set(), "out": set()}
            if n not in self:
                net.add_node(n)
            for e in tails - old["out"]:
                net.add_node_to_edge(e, n, "in")
            for e in heads - old["in"]:
                net.add_node_to_edge(e, n, "out")
            for e in old["out"] - tails:
                net.remove_node_from_edge(e, n, "in", remove_empty=False)
            for e in old["in"] - heads:
                net.remove_node_from_edge(e, n, "out", remove_empty=False)
            return
        edges = set(value)
        if _is_complex(net):
            if n in self and edges == net._node_item(n):
                return
            if n not in self and not edges:
                net.add_node(n)
                return
            raise XGIError(f"The simplices of node {n} cannot be changed in a SimplicialComplex.")
        old = net._node_item(n) if n in self else set()
        if n not in self:
            net.add_node(n)
        for e in edges - old:
            net.add_node_to_edge(e, n)
        for e in old - edges:
            net.remove_node_from_edge(e, n, remove_empty=False)

    def __delitem__(self, n):
        net = self._net
        net._node_item(n)  # IDDict's errors for a missing or unhashable id
        if _is_complex(net):
            net.remove_node(n)
        else:
            net.remove_node(n, remove_empty=False)  # the node goes, its edges stay


class _AttrDict(NetworkDict):
    __slots__ = ()

    def __delitem__(self, key):
        self[key]  # IDDict's errors for a missing or unhashable id
        raise TypeError(f"The attributes of {key} go with it: remove the node or edge instead.")


class NodeAttrDict(_AttrDict, _NodeKeyed):
    """``H._node_attr``: each node's attribute dict itself."""

    __slots__ = ()
    _whole = "_node_attr_dict"

    def __getitem__(self, n):
        return self._net._node_attr_item(n)

    def __setitem__(self, n, attrs):
        _admit(n)
        self._net._set_node_attr_item(n, attrs)


class EdgeAttrDict(_AttrDict, _EdgeKeyed):
    """``H._edge_attr``: each edge's attribute dict itself."""

    __slots__ = ()
    _whole = "_edge_attr_dict"

    def __getitem__(self, e):
        return self._net._edge_attr_item(e)

    def __setitem__(self, e, attrs):
        _admit(e)
        self._net._set_edge_attr_item(e, attrs)
