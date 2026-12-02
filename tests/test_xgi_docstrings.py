"""Every public function and method bound from Rust shows XGI 1.1's docstring.

``tools/xgi_docstrings.py`` writes XGI's docstring of each to ``crates/hypergraph-rs-python/xgi-docs/``, with the
register entries that name it, and the Rust source includes the file. This checks that the files are current
and that the built library shows them.
"""

import inspect

import pytest

xgi = pytest.importorskip("xgi")
import hypergraph_rs as hr  # noqa: E402
from tools import xgi_docstrings  # noqa: E402

DOCS = xgi_docstrings.callables()


def test_the_files_are_current_and_included():
    assert len(DOCS) == 97
    assert xgi_docstrings.check() == 0


def _ours(name):
    if "." in name:
        cls, attr = name.split(".")
        return inspect.getattr_static(getattr(hr, cls), attr)
    return getattr(hr, name)


@pytest.mark.parametrize("name", sorted(DOCS))
def test_help_shows_xgis_docstring(name):
    doc = inspect.cleandoc(_ours(name).__doc__ or "")
    assert doc.startswith(DOCS[name])
    assert doc == xgi_docstrings.text(name, DOCS[name]).rstrip("\n")
