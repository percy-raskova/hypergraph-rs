"""The node and edge views (mirrors the view classes of xgi/core/views.py).

The views are Rust classes: ``NodeView`` and ``EdgeView`` (also the views of a
``SimplicialComplex``), ``DiNodeView`` and ``DiEdgeView``. Each takes XGI's ``(H, bunch=None)``,
and a view or a stat pickles and copies, where XGI's raise ``KeyError('_id_kind')`` (D98). XGI's ``IDView`` is a
``collections.abc.Mapping`` and a ``collections.abc.Set``, in that order, so a view has

- ``keys``, ``items``, ``values`` and ``get``, and ``==`` compares ids *and* attributes
  (``Mapping.__eq__``: ``dict(self.items()) == dict(other.items())``, so ``H.nodes`` equals a dict
  of the same ids and attributes);
- ``isdisjoint``, the comparisons ``<=``, ``<``, ``>=``, ``>`` and the operators ``&``, ``|``,
  ``-``, ``^`` (each side may be any iterable), whose result is a view of the network over the ids
  they give, in the network's order (``IDView._from_iterable`` is ``from_view(self, it)``). An id
  the network does not hold raises ``IDNotFound``, as ``from_view`` does.

The same methods, the standard library's own, are set on the Rust classes here, with XGI's
``_from_iterable``, and the classes are registered as ``Mapping`` and ``Set``, so the views
behave as XGI's in every case the standard library defines.
"""

from abc import ABC
from collections.abc import Mapping, Set

from .. import _hypergraph_rs_core as _core

__all__ = ["NodeView", "EdgeView", "DiNodeView", "DiEdgeView"]


class IDView(Mapping, Set, ABC):
    """The base of the views (XGI's ``IDView``, a ``Mapping`` and a ``Set``).

    The views are Rust classes, so they cannot inherit from a Python class; each is registered
    here, so ``isinstance(H.nodes, IDView)`` and ``issubclass(EdgeView, IDView)`` hold as in XGI.
    XGI's ``IDView`` is never used on its own (its methods read state that only its subclasses
    set), and this one is abstract: the views are its only instances.
    """

    __slots__ = ()

NodeView = _core.NodeView
EdgeView = _core.EdgeView
DiNodeView = _core.DiNodeView
DiEdgeView = _core.DiEdgeView


def _from_iterable(self, it):
    """XGI's ``IDView._from_iterable``: the view of the network over the ids of ``it``."""
    return self.from_view(self, list(it))


def __ne__(self, other):  # noqa: N807 - a dunder set on the class below
    result = self.__eq__(other)
    return result if result is NotImplemented else not result


_METHODS = {
    # Mapping (first in XGI's MRO: its __eq__ wins over Set's)
    "keys": Mapping.keys,
    "items": Mapping.items,
    "values": Mapping.values,
    "get": Mapping.get,
    "__eq__": Mapping.__eq__,
    "__ne__": __ne__,
    "__hash__": None,
    "__reversed__": Mapping.__reversed__,  # None: reversed(view) raises "... is not reversible"
    # Set
    "_from_iterable": _from_iterable,
    "isdisjoint": Set.isdisjoint,
    "__le__": Set.__le__,
    "__lt__": Set.__lt__,
    "__ge__": Set.__ge__,
    "__gt__": Set.__gt__,
    "__and__": Set.__and__,
    "__rand__": Set.__rand__,
    "__or__": Set.__or__,
    "__ror__": Set.__ror__,
    "__sub__": Set.__sub__,
    "__rsub__": Set.__rsub__,
    "__xor__": Set.__xor__,
    "__rxor__": Set.__rxor__,
}

for _cls in (NodeView, EdgeView, DiNodeView, DiEdgeView):
    for _name, _method in _METHODS.items():
        setattr(_cls, _name, _method)
    Mapping.register(_cls)
    Set.register(_cls)
    IDView.register(_cls)

del _cls, _name, _method
