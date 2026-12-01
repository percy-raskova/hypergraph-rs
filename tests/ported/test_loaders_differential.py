"""Differential test of the online data loaders against the real XGI 1.1 (the test-only oracle).

The loaders are XGI's code over the library's networks. Both libraries are given the same responses: a
stand-in for ``requests.get`` serves the catalogs, indexes and data sets of xgi-data, AHORN and BiGG by URL,
and a stand-in for ``urlopen`` serves hypergraphx-data. Each loader then returns the same network (nodes,
edges, members, ids and attributes), prints the same text, warns the same warnings and raises the same
errors, except where the register records a difference: ``_download`` checks certificates by default (D89),
a hypergraphx edge record whose id is falsy keeps it (D90), and ``max_order`` cuts a directed data set by
the order of its edges (D69).
"""

import contextlib
import copy
import gzip
import io
import json
import os
import ssl
import warnings
from unittest.mock import patch

import pytest

xgi_real = pytest.importorskip("xgi")
pytest.importorskip("requests")
import hypergraph_rs as hr  # noqa: E402

XGI_INDEX = "https://raw.githubusercontent.com/xgi-org/xgi-data/main/index.json"
AHORN_CATALOG = "https://ahorn.rwth-aachen.de/api/datasets.json"
HGX_CATALOG = "https://hgx-team.github.io/hypergraphx-data/static/js/related-data.js"
HGX_BASE = "https://cricca.disi.unitn.it/datasets/hypergraphx-data"
BIGG_INDEX = "http://bigg.ucsd.edu/api/v2/models"
BIGG_BASE = "http://bigg.ucsd.edu/static/models/"

HIF = {
    "network-type": "undirected",
    "metadata": {"name": "toy"},
    "nodes": [{"node": "1", "attrs": {"color": "red"}}, {"node": "2"}, {"node": "3"}, {"node": "9"}],
    "edges": [{"edge": "0", "attrs": {"weight": 2}}, {"edge": "1"}, {"edge": "2"}],
    "incidences": [
        {"edge": "0", "node": "1"},
        {"edge": "0", "node": "2"},
        {"edge": "1", "node": "2"},
        {"edge": "1", "node": "3"},
        {"edge": "1", "node": "9"},
        {"edge": "2", "node": "3"},
    ],
}
HIF_DIRECTED = {
    "network-type": "directed",
    "nodes": [{"node": "a"}, {"node": "b"}, {"node": "c"}],
    "edges": [{"edge": "e"}],
    "incidences": [
        {"edge": "e", "node": "a", "direction": "tail"},
        {"edge": "e", "node": "b", "direction": "tail"},
        {"edge": "e", "node": "c", "direction": "head"},
    ],
}
COLLECTION = {
    "type": "collection",
    "datasets": {"first": {"relative-path": "first.json"}, "second": {"relative-path": "second.json"}},
}
XGI_DATA = {
    XGI_INDEX: {
        "toy": {"url": "https://example.org/files/toy.json"},
        "toy-directed": {"url": "https://example.org/files/toy-directed.json"},
        "toy-collection": {"url": "https://example.org/coll/collection.json"},
    },
    "https://example.org/files/toy.json": HIF,
    "https://example.org/files/toy-directed.json": HIF_DIRECTED,
    "https://example.org/coll/collection.json": COLLECTION,
    "https://example.org/coll/first.json": HIF,
    "https://example.org/coll/second.json": HIF_DIRECTED,
}

AHORN_TEXT = "\n".join(
    [
        json.dumps({"name": "ahorn-toy", "year": 2025}),
        "",
        '1 {"label": "a"}',
        '2 {"label": "b"}',
        '1,2,3 {"weight": 1.5}',
        '3,4 {}',
    ]
)
AHORN = {
    AHORN_CATALOG: {
        "datasets": {
            "Toy-Hif": {"slug": "Toy-Hif", "attachments": {"revision-1": {"hif": {"url": "https://a.org/1.gz"}}}},
            "toy-text": {
                "slug": "toy-text",
                "attachments": {
                    "revision-1": {"hif": {"url": "https://a.org/old.gz"}},
                    "revision-3": {"ahorn": {"url": "https://a.org/text.gz"}},
                },
            },
            "no-revisions": {"slug": "no-revisions", "attachments": {"preview": {}}},
            "csv-only": {"slug": "csv-only", "attachments": {"revision-2": {"csv": {"url": "https://a.org/c"}}}},
        }
    },
    "https://a.org/1.gz": gzip.compress(json.dumps(HIF).encode()),
    "https://a.org/text.gz": gzip.compress(AHORN_TEXT.encode()),
}

BIGG_MODEL = {
    "id": "toy_model",
    "metabolites": [{"id": m, "name": m.upper()} for m in ("a", "b", "c", "d")],
    "reactions": [
        {"id": "fwd", "name": "F", "lower_bound": 0, "upper_bound": 1000, "metabolites": {"a": -1, "b": 1}},
        {"id": "rev", "name": "R", "lower_bound": -1000, "upper_bound": 0, "metabolites": {"b": -1, "c": 2}},
        {"id": "both", "name": "B", "lower_bound": -10, "upper_bound": 10, "metabolites": {"a": -1, "d": 1}},
        {"id": "exch", "name": "X", "lower_bound": 0, "upper_bound": 5, "metabolites": {"d": -1}},
        {"id": "empty", "name": "E", "lower_bound": 0, "upper_bound": 5, "metabolites": {}},
        {"id": "off", "name": "O", "lower_bound": 0, "upper_bound": 0, "metabolites": {"a": 1}},
    ],
}
BIGG = {
    BIGG_INDEX: {"results": [{"bigg_id": "toy_model", "organism": "Toy organism"}, {"bigg_id": "other"}]},
    BIGG_BASE + "toy_model.json": BIGG_MODEL,
}

HGX_RECORDS = [
    {"hypergraph_type": "undirected", "hypergraph_metadata": {"name": "hgx-toy"}},
    {"type": "node", "idx": "1", "metadata": {"role": "x"}},
    {"type": "node", "idx": "2"},
    {"type": "node", "idx": "3"},
    {"type": "edge", "interaction": ["1", "2"], "metadata": {"id": "7", "w": 1}},
    {"type": "edge", "interaction": ["1", "2", "3"], "metadata": {"w": 2}},
    {"type": "edge", "interaction": ["3"], "metadata": {"id": "8"}},
    {"type": "other", "interaction": ["1"]},
]
HGX = {
    HGX_CATALOG: b'window.RELATED_DATASETS = [{"name": "ds-a"}, {"name": "ds-b"}, {"title": "no name"}];',
    f"{HGX_BASE}/ds-a/ds-a.json.gz": gzip.compress(json.dumps(HGX_RECORDS).encode()),
}

SERVED = {**XGI_DATA, **AHORN, **BIGG}


class _Response:
    def __init__(self, payload, status=200):
        self.status_code = status
        self.ok = status < 400
        self._payload = payload

    def json(self):
        return json.loads(json.dumps(self._payload))

    @property
    def content(self):
        return self._payload if isinstance(self._payload, bytes) else json.dumps(self._payload).encode()

    @property
    def text(self):
        return self.content.decode()


def _get(url, *args, **kwargs):
    if url in SERVED:
        return _Response(SERVED[url])
    return _Response(None, status=404)


class _UrlResponse:
    def __init__(self, payload):
        self._payload = payload

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False

    def read(self):
        return self._payload


def _clear_caches(lib):
    lib.utils.request_from_url_cached.cache_clear()
    lib.readwrite.hypergraphx_data._download_cached.cache_clear()


def _record(H):
    """A network by value: its type, attributes, nodes and edges, with ids and members."""
    if H is None or isinstance(H, list):
        return H
    if isinstance(H, dict):
        return {k: _record(v) for k, v in sorted(H.items())}

    def attrs(d):
        return sorted((k, repr(v)) for k, v in d.items())

    directed = type(H).__name__ == "DiHypergraph"
    edges = []
    for e in H.edges:
        if directed:
            tail, head = H.edges.dimembers(e)
            members = (sorted(map(repr, tail)), sorted(map(repr, head)))
        else:
            members = sorted(map(repr, H.edges.members(e)))
        edges.append((repr(e), members, attrs(H.edges[e])))
    return (
        type(H).__name__,
        attrs(H._net_attr),
        sorted((repr(n), attrs(H.nodes[n])) for n in H.nodes),
        sorted(edges),
    )


def _call(lib, fname, *args, **kwargs):
    """Call ``lib.<fname>`` with the network stubbed; return what it gives, prints and warns."""
    _clear_caches(lib)
    out = io.StringIO()
    contexts = []

    def urlopen(request, timeout=None, context=None):
        contexts.append(context)
        url = request.full_url
        if url not in HGX:
            raise lib.readwrite.hypergraphx_data.HTTPError(url, 404, "Not Found", {}, None)
        return _UrlResponse(HGX[url])

    def get(url, *a, **kw):
        if url == HGX_CATALOG:
            return _Response(HGX[url])
        return _get(url, *a, **kw)

    with (
        patch("requests.get", side_effect=get),
        patch.object(lib.readwrite.hypergraphx_data, "urlopen", side_effect=urlopen),
        contextlib.redirect_stdout(out),
        warnings.catch_warnings(record=True) as caught,
    ):
        warnings.simplefilter("always")
        try:
            result = ("returns", _record(getattr(lib, fname)(*args, **kwargs)))
        except Exception as e:  # noqa: BLE001 - the error itself is compared
            result = ("raises", type(e).__name__, str(e))
    _clear_caches(lib)
    return result, out.getvalue(), [str(w.message) for w in caught], contexts


CASES = [
    ("load_xgi_data", (), {}),
    ("load_xgi_data", ("toy",), {}),
    ("load_xgi_data", ("TOY",), {"cache": False}),
    ("load_xgi_data", ("toy",), {"nodetype": int, "edgetype": int}),
    ("load_xgi_data", ("toy",), {"max_order": 1}),
    ("load_xgi_data", ("toy-directed",), {}),
    ("load_xgi_data", ("toy-collection",), {}),
    ("load_xgi_data", ("toy-collection",), {"nodetype": str, "cache": False}),
    ("load_xgi_data", ("missing",), {}),
    ("load_xgi_data", ("toy",), {"read": True}),
    ("load_xgi_data", ("toy",), {"path": "somewhere"}),
    ("load_ahorn_data", (), {}),
    ("load_ahorn_data", ("Toy-Hif",), {}),
    ("load_ahorn_data", ("Toy-Hif",), {"cache": False, "nodetype": int, "edgetype": int, "max_order": 1}),
    ("load_ahorn_data", ("toy-text",), {}),
    ("load_ahorn_data", ("toy-text",), {"nodetype": str}),
    ("load_ahorn_data", ("no-revisions",), {}),
    ("load_ahorn_data", ("csv-only",), {}),
    ("load_ahorn_data", ("toy-hif",), {}),
    ("load_bigg_data", (), {}),
    ("load_bigg_data", ("toy_model",), {}),
    ("load_bigg_data", ("toy_model",), {"cache": False}),
    ("load_bigg_data", ("missing",), {}),
    ("load_hypergraphx_data", (), {}),
    ("load_hypergraphx_data", ("ds-a",), {}),
    ("load_hypergraphx_data", ("ds-a",), {"cache": False, "nodetype": int, "edgetype": int}),
    ("load_hypergraphx_data", ("ds-a",), {"max_order": 1}),
    ("load_hypergraphx_data", ("ds-b",), {}),
    ("load_hypergraphx_data", ("ds-c",), {}),
]


@pytest.mark.parametrize("fname, args, kwargs", CASES)
def test_loader_is_xgis(fname, args, kwargs):
    ours = _call(hr, fname, *args, **kwargs)
    theirs = _call(xgi_real, fname, *args, **kwargs)
    assert ours[:3] == theirs[:3]


def _unordered(hif):
    """A HIF document with its lists of nodes, edges and incidences as sets: both libraries write a
    directed edge's tail and head in set order, which follows the hash of each id."""
    if isinstance(hif, dict):
        return {k: _unordered(v) for k, v in hif.items()}
    if isinstance(hif, list):
        return sorted(json.dumps(v, sort_keys=True) for v in hif)
    return hif


@pytest.mark.parametrize("dataset", ["toy", "toy-directed", "toy-collection"])
def test_download_xgi_data_writes_xgis_files(tmp_path, dataset):
    def run(lib):
        path = tmp_path / lib.__name__
        path.mkdir()
        result = _call(lib, "download_xgi_data", dataset, path=str(path), collection_name="")
        files = {f: _unordered(json.loads((path / f).read_text())) for f in sorted(os.listdir(path))}
        return result[:3], files

    assert run(hr) == run(xgi_real)


@pytest.mark.parametrize("mode", ["json", "raw", "text", "bogus"])
@pytest.mark.parametrize("fname", ["request_from_url", "request_from_url_cached"])
def test_request_from_url_is_xgis(fname, mode):
    def run(lib):
        _clear_caches(lib)
        with patch("requests.get", side_effect=_get):
            try:
                return ("returns", getattr(lib, fname)(XGI_INDEX, mode=mode))
            except Exception as e:  # noqa: BLE001
                return ("raises", type(e).__name__, str(e))
            finally:
                _clear_caches(lib)

    assert run(hr) == run(xgi_real)


@pytest.mark.parametrize("fname", ["request_from_url", "request_from_url_cached"])
def test_request_errors_and_retries_are_xgis(fname):
    """404 is not retried; 503 and connection errors are retried with XGI's backoff schedule."""
    import requests

    def run(lib, side_effect):
        _clear_caches(lib)
        backoffs = []
        calls = []
        # The module that holds _get_with_retry looks its backoff up at call time; the stand-in
        # records XGI's schedule and sleeps for none of it.
        module = hr.utils._http if lib is hr else xgi_real.utils.utilities
        schedule = module._backoff_for_attempt

        def backoff(attempt):
            backoffs.append(schedule(attempt))
            return 0.0

        def get(url, *a, **kw):
            calls.append(url)
            return side_effect(len(calls))

        with patch("requests.get", side_effect=get), patch.object(module, "_backoff_for_attempt", side_effect=backoff):
            try:
                result = ("returns", getattr(lib, fname)("https://example.org/x", retries=4))
            except Exception as e:  # noqa: BLE001
                result = ("raises", type(e).__name__, str(e))
        _clear_caches(lib)
        return result, len(calls), backoffs

    def status(code):
        return lambda n: _Response({"n": n}, status=code)

    def flaky(n):
        if n < 3:
            raise requests.ConnectionError
        return _Response({"n": n})

    def down(n):
        raise requests.ConnectionError

    for side_effect in (status(404), status(503), flaky, down):
        ours, theirs = run(hr, side_effect), run(xgi_real, side_effect)
        assert ours == theirs
    assert ours[1:] == (4, [1.0, 2.0, 4.0])


def test_download_checks_certificates_by_default():
    """D89: ``_download`` hands urlopen a context that checks certificates; XGI's turns the check off."""
    ours = _call(hr, "load_hypergraphx_data", "ds-a")[3]
    theirs = _call(xgi_real, "load_hypergraphx_data", "ds-a")[3]
    assert [c.verify_mode for c in ours] == [ssl.CERT_REQUIRED]
    assert [c.check_hostname for c in ours] == [True]
    assert [c.verify_mode for c in theirs] == [ssl.CERT_NONE]


def test_download_can_turn_the_check_off():
    """XGI's switch is kept: ``verify_ssl=False`` gives the unverified context XGI uses by default."""
    seen = []

    def urlopen(request, timeout=None, context=None):
        seen.append(context)
        return _UrlResponse(b"payload")

    with patch.object(hr.readwrite.hypergraphx_data, "urlopen", side_effect=urlopen):
        assert hr.readwrite.hypergraphx_data._download("https://example.org/d", verify_ssl=False) == b"payload"
    assert [c.verify_mode for c in seen] == [ssl.CERT_NONE]


@pytest.mark.parametrize("edgetype", [None, int])
def test_hypergraphx_falsy_edge_id_is_kept(edgetype):
    """D90: an edge record with id 0 (or "0" cast to int) keeps it; XGI gives the edge a fresh id."""
    first = "1" if edgetype else 1
    zero = "0" if edgetype else 0
    records = [
        {"type": "edge", "interaction": [1, 2], "metadata": {"id": first}},
        {"type": "edge", "interaction": [2, 3], "metadata": {"id": zero}},
    ]
    # _load_hypergraph pops each edge record's id, so each library reads its own copy.
    ours = hr.readwrite.hypergraphx_data._load_hypergraph(copy.deepcopy(records), edgetype=edgetype)
    theirs = xgi_real.readwrite.hypergraphx_data._load_hypergraph(copy.deepcopy(records), edgetype=edgetype)
    assert ours.edges.members(dtype=dict) == {1: {1, 2}, 0: {2, 3}}
    assert theirs.edges.members(dtype=dict) == {1: {1, 2}, 2: {2, 3}}


def test_max_order_cuts_a_directed_data_set():
    """D69: a directed edge's order counts its tail and head; XGI's max_edge_order is 1 for every
    DiHypergraph, so max_order=1 cuts nothing and max_order=2 raises."""
    ours = _call(hr, "load_xgi_data", "toy-directed", max_order=1)[0]
    theirs = _call(xgi_real, "load_xgi_data", "toy-directed", max_order=1)[0]
    assert ours == ("returns", ("DiHypergraph", [], [("'a'", []), ("'b'", []), ("'c'", [])], []))
    uncut = _call(xgi_real, "load_xgi_data", "toy-directed")[0]
    assert theirs == uncut
    assert _call(xgi_real, "load_xgi_data", "toy-directed", max_order=2)[0][:2] == ("raises", "XGIError")
    assert _call(hr, "load_xgi_data", "toy-directed", max_order=2)[0] == uncut
