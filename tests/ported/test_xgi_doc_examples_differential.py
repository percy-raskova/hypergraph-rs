"""XGI 1.1's documentation examples, run against the library.

Every example in XGI's docstrings (the ``>>>`` lines, 645 of them in 116 docstrings) runs with
``import xgi`` read as ``import hypergraph_rs as xgi``, and must print what XGI's documentation
says it prints. An exception is compared by its class name and message: the class is the library's
own, ``hypergraph_rs.exception.XGIError`` where XGI's example shows ``xgi.exception.XGIError``
(D35). The examples run in a fresh interpreter, since some of them change the library's global
state, as a custom stat does.

``KNOWN`` lists the examples whose output differs by a registered divergence, by their position
in the docstring; the test checks that exactly those differ.
"""

import json
import os
import subprocess
import sys

import pytest

pytest.importorskip("xgi")

KNOWN = {
    # The same seed gives the library's own shuffle, not XGI's (D43).
    "xgi.core.hypergraph.Hypergraph.random_edge_shuffle": {"D43": [3]},
}

_RUNNER = r"""
import doctest, importlib, io, json, os, pkgutil, re, sys, warnings

warnings.simplefilter("ignore")
import xgi
import hypergraph_rs

def rewrite(src):
    src = re.sub(r"^import xgi$", "import hypergraph_rs as xgi", src, flags=re.M)
    src = re.sub(r"^import xgi\.", "import hypergraph_rs.", src, flags=re.M)
    return re.sub(r"^from xgi(\.| )", r"from hypergraph_rs\1", src, flags=re.M)

finder = doctest.DocTestFinder(exclude_empty=True)
found = {}
for name in ["xgi"] + sorted(m.name for m in pkgutil.walk_packages(xgi.__path__, "xgi.")):
    module = importlib.import_module(name)
    for test in finder.find(module, name):
        if test.examples and (test.filename, test.lineno) not in {(t.filename, t.lineno) for t in found.values()}:
            found.setdefault(test.name, test)

flags = doctest.ELLIPSIS | doctest.NORMALIZE_WHITESPACE
results = {}
for name, test in sorted(found.items()):
    for ex in test.examples:
        ex.source = rewrite(ex.source)
        if ex.exc_msg is not None:
            ex.exc_msg = re.sub(r"^xgi\.", "hypergraph_rs.", ex.exc_msg)
    test.globs = {"xgi": hypergraph_rs}
    failed = []

    class Runner(doctest.DocTestRunner):
        def report_failure(self, out, test, example, got):
            failed.append(test.examples.index(example))

        def report_unexpected_exception(self, out, test, example, exc_info):
            failed.append(test.examples.index(example))

    run = Runner(optionflags=flags).run(test, out=lambda s: None, clear_globs=True)
    results[name] = {"attempted": run.attempted, "failed": failed}
print(json.dumps(results))
"""


@pytest.fixture(scope="module")
def results():
    env = dict(os.environ, MPLBACKEND="Agg")
    run = subprocess.run(
        [sys.executable, "-c", _RUNNER], env=env, capture_output=True, text=True, check=False
    )
    assert run.returncode == 0, run.stderr[-3000:]
    return json.loads(run.stdout.splitlines()[-1])


def test_every_docstring_with_examples_is_run(results):
    assert len(results) == 116
    assert sum(r["attempted"] for r in results.values()) == 645
    assert set(KNOWN) <= set(results)


def test_every_example_prints_what_xgi_documents(results):
    differ = {name: r["failed"] for name, r in results.items() if r["failed"]}
    expected = {name: sorted(i for ids in known.values() for i in ids) for name, known in KNOWN.items()}
    assert differ == expected
