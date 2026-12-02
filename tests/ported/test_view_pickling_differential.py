"""Differential test of the view classes' constructors and of pickling and copying a view or a stat, against
the real XGI 1.1 (the oracle).

- ``NodeView(H, bunch=None)`` and its siblings take XGI's arguments and, for a bunch of distinct ids of
  ``H``, hold XGI's ids in XGI's order (the bunch's).
- D98: a bunch with an id ``H`` does not hold raises ``IDNotFound``, a repeated id is held once, and
  views and stats pickle and copy. XGI keeps an unknown id and each repeat, and its ``IDView.__setstate__``
  reads ``_id_kind``, which ``__getstate__`` never writes, so pickling or copying a view, or deep-copying
  or pickling a stat, raises ``KeyError('_id_kind')``.
"""

import copy
import inspect
import pickle

import pytest

xgi = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402
from hypergraph_rs.core import views as hv  # noqa: E402
from hypergraph_rs.exception import IDNotFound  # noqa: E402
from xgi.core import views as xv  # noqa: E402

CLASSES = {
    "Hypergraph": ([[1, 2, 3], [3, 4], ["a", 4], [5]], "NodeView", "EdgeView"),
    "SimplicialComplex": ([[1, 2, 3], [3, 4], ["a", 4]], "NodeView", "EdgeView"),
    "DiHypergraph": ([([1, 2], [3]), ([3], [4, "a"]), (["a"], [1])], "DiNodeView", "DiEdgeView"),
}
CASES = [(cls, kind) for cls in CLASSES for kind in ("nodes", "edges")]
IDS = [f"{cls}.{kind}" for cls, kind in CASES]


def _pair(cls):
    data = CLASSES[cls][0]
    H, X = getattr(hr, cls)(data), getattr(xgi, cls)(data)
    for net in (H, X):
        net.set_node_attributes({n: {"w": i} for i, n in enumerate(net.nodes)})
        net.set_edge_attributes({e: {"w": -i} for i, e in enumerate(net.edges)})
    return H, X


def _view_class(lib_views, cls, kind):
    return getattr(lib_views, CLASSES[cls][1 if kind == "nodes" else 2])


def _round_trips():
    return {
        "pickle": lambda o: pickle.loads(pickle.dumps(o)),
        "copy": copy.copy,
        "deepcopy": copy.deepcopy,
    }


@pytest.mark.parametrize("name", ["NodeView", "EdgeView", "DiNodeView", "DiEdgeView"])
def test_constructor_signature_is_xgis(name):
    assert inspect.signature(getattr(hv, name)) == inspect.signature(getattr(xv, name))


@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_constructor_holds_xgis_ids(cls, kind):
    H, X = _pair(cls)
    ours_cls, theirs_cls = _view_class(hv, cls, kind), _view_class(xv, cls, kind)
    assert list(ours_cls(H)) == list(theirs_cls(X)) == list(getattr(H, kind))
    assert list(ours_cls(H, None)) == list(theirs_cls(X, None))
    every = list(getattr(X, kind))
    for bunch in (every[::-1], every[1:2], [], every[::2], tuple(every[::-1]), iter(every[::-1])):
        bunch = list(bunch)
        ours, theirs = ours_cls(H, bunch), theirs_cls(X, bunch)
        assert list(ours) == list(theirs) == bunch
        assert len(ours) == len(theirs)
        assert {i: dict(ours[i]) for i in ours} == {i: dict(theirs[i]) for i in theirs}
        assert type(ours).__name__ == type(theirs).__name__
        assert type(ours) is type(getattr(H, kind))


@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_a_constructed_view_reads_its_stats_as_xgi(cls, kind):
    H, X = _pair(cls)
    bunch = list(getattr(X, kind))[::-1][:3]
    ours, theirs = _view_class(hv, cls, kind)(H, bunch), _view_class(xv, cls, kind)(X, bunch)
    assert ours.attrs("w").asdict() == theirs.attrs("w").asdict()
    stat = "degree" if kind == "nodes" else "order"
    assert getattr(ours, stat).asdict() == getattr(theirs, stat).asdict()
    mode = "geq" if kind == "nodes" else "leq"
    assert list(ours.filterby_attr("w", -1, mode)) == list(theirs.filterby_attr("w", -1, mode))
    assert list(ours.filterby(stat, 1, "geq")) == list(theirs.filterby(stat, 1, "geq"))


@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_d98_an_unknown_id_raises(cls, kind):
    H, X = _pair(cls)
    ours_cls, theirs_cls = _view_class(hv, cls, kind), _view_class(xv, cls, kind)
    with pytest.raises(IDNotFound, match=r"IDs \{'missing'\} not in the hypergraph"):
        ours_cls(H, [list(getattr(H, kind))[0], "missing"])
    # XGI keeps the id, and the view fails when it reads it.
    theirs = theirs_cls(X, ["missing"])
    assert list(theirs) == ["missing"]
    with pytest.raises(KeyError):
        theirs["missing"]


@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_d98_a_repeated_id_is_held_once(cls, kind):
    H, X = _pair(cls)
    first = list(getattr(X, kind))[0]
    ours = _view_class(hv, cls, kind)(H, [first, first])
    theirs = _view_class(xv, cls, kind)(X, [first, first])
    assert list(ours) == [first] and len(ours) == 1
    assert list(theirs) == [first, first] and len(theirs) == 2


@pytest.mark.parametrize("name", ["NodeView", "EdgeView", "DiNodeView", "DiEdgeView"])
def test_d98_another_class_of_network_is_refused(name):
    other = hr.Hypergraph([[1, 2]]) if name.startswith("Di") else hr.DiHypergraph([([1], [2])])
    for net in (other, None, [1, 2]):
        with pytest.raises(TypeError, match="is not an instance of"):
            getattr(hv, name)(net)


@pytest.mark.parametrize("how", ["pickle", "copy", "deepcopy"])
@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_d98_a_view_pickles_and_copies(cls, kind, how):
    H, X = _pair(cls)
    trip = _round_trips()[how]
    every = list(getattr(H, kind))
    for view, theirs in (
        (getattr(H, kind), getattr(X, kind)),
        (getattr(H, kind)(every[1:]), getattr(X, kind)(every[1:])),
        (_view_class(hv, cls, kind)(H, every[::-1]), _view_class(xv, cls, kind)(X, every[::-1])),
    ):
        got = trip(view)
        assert type(got) is type(view)
        assert list(got) == list(view)
        assert {i: dict(got[i]) for i in got} == {i: dict(view[i]) for i in view}
        assert got.attrs("w").asdict() == view.attrs("w").asdict()
        with pytest.raises(KeyError, match="_id_kind"):
            trip(theirs)


@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_a_copied_view_reads_its_own_network(cls, kind):
    H, _ = _pair(cls)
    first = list(getattr(H, kind))[0]
    sub = getattr(H, kind)([first])
    # A shallow copy reads the same network; a deep copy or a pickle reads a copy of it.
    assert copy.copy(getattr(H, kind)) is getattr(H, kind)
    shallow, deep, pickled = copy.copy(sub), copy.deepcopy(sub), pickle.loads(pickle.dumps(sub))
    getattr(H, kind)[first]["w"] = "changed"
    assert shallow[first]["w"] == "changed"
    assert deep[first]["w"] != "changed" and pickled[first]["w"] != "changed"


@pytest.mark.parametrize("how", ["pickle", "deepcopy"])
@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_a_view_copied_with_its_network_is_the_copys_view(cls, kind, how):
    H, _ = _pair(cls)
    H2, view, sub = _round_trips()[how]([H, getattr(H, kind), getattr(H, kind)(list(getattr(H, kind))[:1])])
    assert view is getattr(H2, kind)
    first = list(sub)[0]
    getattr(H2, kind)[first]["w"] = "changed"
    assert sub[first]["w"] == "changed"


def test_a_view_of_removed_ids_pickles_what_it_holds():
    H = hr.Hypergraph([[1, 2, 3], [3, 4]])
    view = H.nodes([1, 2])
    H.remove_node(1)
    assert list(view) == [2]
    assert list(pickle.loads(pickle.dumps(view))) == [2]


@pytest.mark.parametrize("cls,kind", CASES, ids=IDS)
def test_d98_a_stat_pickles_and_copies(cls, kind):
    H, X = _pair(cls)
    stat = "degree" if kind == "nodes" else "order"
    view, theirs = getattr(H, kind), getattr(X, kind)
    stats = [
        (getattr(view, stat), getattr(theirs, stat)),
        (view.attrs("w"), theirs.attrs("w")),
        (view(list(view)[1:]).attrs("w"), theirs(list(theirs)[1:]).attrs("w")),
        (view.multi([stat, "attrs"]), theirs.multi([stat, "attrs"])),
    ]
    for ours, xgis in stats:
        for how, trip in _round_trips().items():
            got = trip(ours)
            assert type(got) is type(ours)
            assert got.asdict() == ours.asdict() == xgis.asdict()
            if how == "copy":
                # XGI copies a stat shallowly, sharing its view.
                assert trip(xgis).asdict() == xgis.asdict()
            else:
                with pytest.raises(KeyError, match="_id_kind"):
                    trip(xgis)
