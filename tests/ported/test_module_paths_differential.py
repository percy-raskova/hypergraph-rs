"""Differential test of XGI's module paths against the real XGI 1.1 (the test-only oracle).

Code written for XGI imports from its submodules as well as from the package: `from
xgi.algorithms.connected import is_connected`, `xgi.core.hypergraph.Hypergraph`,
`from xgi.readwrite.edgelist import generate_edgelist`. Every module of XGI's package tree is
walked here, and each one must exist at the same path under `hypergraph_rs`, with the same
`__all__`, every public name XGI's module defines, and the package's own objects (a name is one
object at every path it is exported from). Attribute access to a submodule (`xgi.convert.graph`)
is compared in a fresh interpreter, so no import made by the test itself can satisfy it.
"""

import importlib
import json
import pkgutil
import subprocess
import sys
import types

import numpy as np
import pytest

xgi_real = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402
from hypergraph_rs.core.views import IDView  # noqa: E402

# XGI modules not yet at their path here, each with the reason. A module added later must leave
# this table, or the test that the table is exact fails.
PENDING = {
    "xgi.skill": "XGI's agent skill (SKILL.md); written once the drawing and layout functions it "
    "documents are bound, so that every snippet in it runs",
}

XGI_MODULES = sorted(m.name for m in pkgutil.walk_packages(xgi_real.__path__, "xgi."))
PORTED = [n for n in XGI_MODULES if n not in PENDING]


def _ours(name):
    return "hypergraph_rs" + name[len("xgi") :]


def _defined_here(module):
    """The public names a module defines itself (not those it imports), and its `__all__`."""
    own = {
        k
        for k, v in vars(module).items()
        if not k.startswith("_")
        and not isinstance(v, types.ModuleType)
        and getattr(v, "__module__", None) == module.__name__
    }
    return own | set(getattr(module, "__all__", ()))


def test_the_pending_table_is_exact():
    missing = []
    for name in XGI_MODULES:
        try:
            importlib.import_module(_ours(name))
        except ModuleNotFoundError:
            missing.append(name)
    assert sorted(missing) == sorted(PENDING)


@pytest.mark.parametrize("name", PORTED)
def test_the_module_exists_with_xgi_s_all(name):
    theirs = importlib.import_module(name)
    ours = importlib.import_module(_ours(name))
    assert getattr(ours, "__all__", None) == getattr(theirs, "__all__", None)


@pytest.mark.parametrize("name", PORTED)
def test_the_module_has_every_public_name_xgi_s_defines(name):
    theirs = importlib.import_module(name)
    ours = importlib.import_module(_ours(name))
    assert sorted(k for k in _defined_here(theirs) if not hasattr(ours, k)) == []


@pytest.mark.parametrize("name", PORTED)
def test_a_name_is_one_object_at_every_path(name):
    """Where XGI exports one object at several paths (`xgi.algorithms.connected.is_connected is
    xgi.is_connected`), so does the port. Where XGI's paths hold different objects of one name
    (`xgi.local_clustering_coefficient`, an algorithm, and `xgi.stats.nodestats`'s, a stat), the
    port's may differ too."""
    theirs = importlib.import_module(name)
    ours = importlib.import_module(_ours(name))
    parents = (
        importlib.import_module(name.rsplit(".", 1)[0]),
        importlib.import_module(_ours(name).rsplit(".", 1)[0]),
    )
    holders = (parents, (xgi_real, hr))
    for k in getattr(theirs, "__all__", ()):
        for their_holder, our_holder in holders:
            if getattr(their_holder, k, None) is getattr(theirs, k):
                assert getattr(our_holder, k) is getattr(ours, k), (our_holder.__name__, k)


_ATTRIBUTE_PROBE = r"""
import importlib, json, sys
root = importlib.import_module(sys.argv[2])
out = {}
for name in json.loads(sys.argv[1]):
    obj = root
    for part in name.split(".")[1:]:
        obj = getattr(obj, part, None)
        if obj is None:
            break
    out[name] = None if obj is None else type(obj).__name__
print(json.dumps(out))
"""


def _probe(root):
    run = subprocess.run(
        [sys.executable, "-c", _ATTRIBUTE_PROBE, json.dumps(XGI_MODULES), root],
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(run.stdout)


def test_submodules_are_attributes_after_importing_the_package_alone():
    """After `import xgi` alone, `xgi.algorithms.connected` is a module and `xgi.drawing.draw`
    is the drawing function (XGI's package star-imports over the module's name)."""
    theirs, ours = _probe("xgi"), _probe("hypergraph_rs")
    differ = {
        k: (theirs[k], ours[k]) for k in theirs if k not in PENDING and theirs[k] != ours[k]
    }
    assert differ == {}
    assert ours["xgi.drawing.draw"] == "function"


def test_importing_the_draw_module_by_path_leaves_the_function():
    code = (
        "import {0}, {0}.drawing.draw as m\n"
        "from {0}.drawing.draw import draw_nodes\n"
        "print(type(m).__name__, type({0}.drawing.draw).__name__, m is {0}.draw)\n"
    )
    out = [
        subprocess.run(
            [sys.executable, "-c", code.format(root)], capture_output=True, text=True, check=True
        ).stdout
        for root in ("xgi", "hypergraph_rs")
    ]
    assert out[0] == out[1] == "function function True\n"


@pytest.mark.parametrize(
    "make",
    [
        lambda lib: lib.Hypergraph([[1, 2, 3], [2, 3]]),
        lambda lib: lib.DiHypergraph([([1], [2, 3])]),
        lambda lib: lib.SimplicialComplex([[1, 2, 3]]),
    ],
    ids=["Hypergraph", "DiHypergraph", "SimplicialComplex"],
)
def test_every_view_is_an_idview(make):
    theirs, ours = make(xgi_real), make(hr)
    for attr in ("nodes", "edges"):
        assert isinstance(getattr(theirs, attr), xgi_real.core.views.IDView)
        assert isinstance(getattr(ours, attr), IDView)
        assert issubclass(type(getattr(ours, attr)), IDView)
    assert not isinstance({}, IDView)
    with pytest.raises(TypeError):
        IDView()


EDGES = [
    [[0, 1, 2], [1, 2], [2, 3, 0], [3]],
    [[0, 1], [1, 2], [2, 0], [0, 1, 2, 3, 4]],
]


@pytest.mark.parametrize("edges", EDGES)
def test_apply_matches_xgi(edges):
    x = np.arange(1.0, 1.0 + 1 + max(max(e) for e in edges))
    theirs = xgi_real.algorithms.centrality.apply(xgi_real.Hypergraph(edges), x)
    ours = hr.algorithms.centrality.apply(hr.Hypergraph(edges), x)
    assert np.array_equal(theirs, ours)
    product = lambda v, e: np.prod(v[list(e)])  # noqa: E731
    theirs = xgi_real.algorithms.centrality.apply(xgi_real.Hypergraph(edges), x, product)
    ours = hr.algorithms.centrality.apply(hr.Hypergraph(edges), x, product)
    assert np.array_equal(theirs, ours)


@pytest.mark.parametrize(
    "edges",
    EDGES + [[["a", "b"], ["b", "c", "d"]], {"e1": [1, 2], "e2": [3]}],
)
@pytest.mark.parametrize("delimiter", [" ", ","])
def test_the_edgelist_generators_match_xgi(edges, delimiter):
    from hypergraph_rs.readwrite.bipartite import generate_bipartite_edgelist
    from hypergraph_rs.readwrite.edgelist import generate_edgelist
    from xgi.readwrite.bipartite import generate_bipartite_edgelist as theirs_bipartite
    from xgi.readwrite.edgelist import generate_edgelist as theirs_edgelist

    H, G = hr.Hypergraph(edges), xgi_real.Hypergraph(edges)
    assert list(generate_edgelist(H, delimiter)) == list(theirs_edgelist(G, delimiter))
    assert list(generate_bipartite_edgelist(H, delimiter)) == list(
        theirs_bipartite(G, delimiter)
    )


def test_crest_r_is_xgi_s_colormap():
    pytest.importorskip("matplotlib")
    t = np.linspace(0.0, 1.0, 11)
    theirs, ours = xgi_real.utils.crest_r(), hr.utils.crest_r()
    assert ours.name == theirs.name
    assert np.array_equal(ours(t), theirs(t))
    assert hr.utils.utilities.crest_r is hr.utils.crest_r
    assert "crest_r" not in hr.utils.__all__ and "crest_r" not in xgi_real.utils.__all__
