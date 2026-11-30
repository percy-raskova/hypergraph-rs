"""The 2026-11-30 signature-parity pass, checked against XGI 1.1 side by side.

Each test runs the same call on both libraries and compares what comes back. Where the two are meant to
differ (registered in compat/divergences.toml), the test pins both sides. The measurements are in
docs/superpowers/specs/evidence/2026-11-30-signature-parity.md.
"""

import bz2
import gzip
import io
import lzma
import pathlib

import pytest
import xgi

import hypergraph_rs as hr

LIBS = pytest.mark.parametrize("M", [xgi, hr], ids=["xgi", "hr"])


def members(H) -> dict:
    return {e: set(m) for e, m in H.edges.members(dtype=dict).items()}


def both(f):
    """f(M) on each library; an exception becomes its type name, so raising alike counts as agreeing."""
    out = []
    for M in (xgi, hr):
        try:
            out.append(f(M))
        except Exception as e:  # noqa: BLE001 - the type is the result
            out.append(type(e).__name__)
    return out


def assert_same(f) -> None:
    ours_xgi, ours = both(f)
    assert ours == ours_xgi


# Edgelist parsing follows XGI's line rules.


@pytest.mark.parametrize(
    ("lines", "kwargs"),
    [
        (["1 2", "2 3 4"], {}),
        (["1 2\n", "\n", "3 4\n"], {}),
        (["1 2", "   ", "3"], {}),
        (["1, 2", "3,,4"], {"delimiter": ","}),
        (["a::b", "c:d::e"], {"delimiter": "::"}),
        (["1 2 # x", "# all", "3"], {}),
        (["1 2 #", "3 4"], {"comments": None}),
        (["1 2", "2 3"], {"nodetype": int}),
        (["x 2"], {"nodetype": int}),
        (["1 2"], {"delimiter": ""}),
    ],
)
def test_parse_edgelist_matches(lines, kwargs):
    assert_same(lambda M: members(M.parse_edgelist(lines, **kwargs)))


def test_parse_edgelist_node_ids_are_str_without_nodetype():
    """Before this pass the library gave int node ids here; XGI gives the str entries."""
    H = hr.parse_edgelist(["1 2", "3"])
    assert set(H.nodes) == {"1", "2", "3"}
    assert all(type(n) is str for n in H.nodes)
    assert set(H.edges) == {0, 1}


@pytest.mark.parametrize(
    ("lines", "kwargs"),
    [
        (["a e1", "b e1", "a e2"], {}),
        (["e1 a", "e1 b"], {"dual": True}),
        (["a e1", "", "b e1"], {}),
        (["a e1\n", "\n"], {}),
        (["a e1", "b"], {}),
        (["a e1 x"], {}),
        (["1,e1", "2, e1"], {"delimiter": ","}),
        (["1 2", "3 2"], {"nodetype": int, "edgetype": int}),
    ],
)
def test_parse_bipartite_edgelist_matches(lines, kwargs):
    assert_same(lambda M: members(M.parse_bipartite_edgelist(lines, **kwargs)))


def test_an_empty_line_with_a_delimiter_is_an_empty_edge():
    """Registered (upstream-bug): XGI's `"".split(",")` is `[""]`, a node named "" ."""
    lines = ["1,2\n", "\n"]
    assert members(xgi.parse_edgelist(lines, delimiter=",")) == {0: {"1", "2"}, 1: {""}}
    assert members(hr.parse_edgelist(lines, delimiter=",")) == {0: {"1", "2"}, 1: set()}


# Files: paths, file objects, compression, encodings.


@pytest.mark.parametrize(
    ("suffix", "decompress"),
    [(".gz", gzip.decompress), (".bz2", bz2.decompress), (".xz", lzma.decompress)],
)
def test_compressed_edgelists_cross_read(tmp_path, suffix, decompress):
    H = [[1, 2, 3], [3, 4]]
    for writer, reader in ((xgi, hr), (hr, xgi)):
        path = tmp_path / f"{writer.__name__}{suffix}"
        writer.write_edgelist(writer.Hypergraph(H), path, compresslevel=3)
        assert decompress(path.read_bytes()).count(b"\n") == 2
        assert members(reader.read_edgelist(path, nodetype=int)) == {0: {1, 2, 3}, 1: {3, 4}}


def test_format_overrides_the_extension(tmp_path):
    path = tmp_path / "plain.txt"
    hr.write_edgelist(hr.Hypergraph([[1, 2]]), path, format="gz")
    assert path.read_bytes()[:2] == b"\x1f\x8b"
    assert members(xgi.read_edgelist(path, nodetype=int)) == {0: {1, 2}}
    assert members(hr.read_edgelist(str(path), nodetype=int)) == {0: {1, 2}}


def test_bad_writer_keywords_raise_as_xopen_does(tmp_path):
    path = tmp_path / "x.txt"
    assert_same(lambda M: M.write_edgelist(M.Hypergraph([[1]]), path, bogus=1))
    assert_same(lambda M: M.write_edgelist(M.Hypergraph([[1]]), path, format="zip"))


def test_encoding_round_trips(tmp_path):
    for M in (xgi, hr):
        path = tmp_path / f"{M.__name__}.txt"
        M.write_edgelist(M.Hypergraph([["é", "ü"]]), path, encoding="latin-1")
        assert path.read_bytes() in (b"\xe9 \xfc\n", b"\xfc \xe9\n")
    path = tmp_path / "hypergraph_rs.txt"
    assert_same(lambda M: members(M.read_edgelist(path, encoding="latin-1")))
    assert_same(lambda M: M.read_edgelist(path))


def test_file_objects_and_missing_files(tmp_path):
    assert_same(lambda M: members(M.read_edgelist(io.StringIO("1 2\n3 4\n"))))
    assert_same(lambda M: members(M.read_edgelist(io.BytesIO(b"1 2\n3 4\n"))))
    assert_same(lambda M: M.read_edgelist(tmp_path / "missing.txt"))


def test_bipartite_writer_takes_xopen_keywords(tmp_path):
    for M in (xgi, hr):
        path = tmp_path / f"{M.__name__}.bz2"
        M.write_bipartite_edgelist(M.Hypergraph({"e": [1, 2]}), path, compresslevel=5)
        assert members(M.read_bipartite_edgelist(path)) == {"e": {"1", "2"}}


def test_hif_writes_compressed(tmp_path):
    for M in (xgi, hr):
        path = tmp_path / f"{M.__name__}.json.gz"
        M.write_hif(M.Hypergraph([[1, 2], [2, 3]]), path, compresslevel=9)
        assert members(M.read_hif(path)) == {0: {1, 2}, 1: {2, 3}}


def test_incidence_reader_keeps_isolated_nodes(tmp_path):
    """Registered: XGI adds only the nodes that belong to an edge, in row-major first appearance."""
    path = tmp_path / "m.txt"
    path.write_text("# comment\n0 1\n1 0\n0 0\n")
    theirs = xgi.read_incidence_matrix(path)
    ours = hr.read_incidence_matrix(path)
    assert list(theirs.nodes) == [0, 1] and list(theirs.edges) == [1, 0]
    assert list(ours.nodes) == [0, 1, 2] and list(ours.edges) == [0, 1]
    assert members(ours) == members(theirs)


def test_incidence_reader_rejects_what_loadtxt_rejects(tmp_path):
    path = tmp_path / "m.txt"
    path.write_text("1 x\n")
    assert_same(lambda M: M.read_incidence_matrix(path))
    path.write_text("1 0\n1\n")
    assert_same(lambda M: M.read_incidence_matrix(path))


# create_using and default.


def test_create_using_reuses_and_clears_an_instance():
    def run(M):
        H = M.Hypergraph([[9, 8], [7]])
        H["name"] = "old"
        out = M.parse_edgelist(["1 2", "3"], create_using=H)
        # XGI's clear() keeps the edge-id counter, so the new edges are 2 and 3.
        return out is H, members(H), "name" in H._net_attr if M is xgi else _has_name(H)

    assert_same(run)


def _has_name(H) -> bool:
    try:
        H["name"]
    except Exception:  # noqa: BLE001
        return False
    return True


@pytest.mark.parametrize("cls", ["Hypergraph", "DiHypergraph", "SimplicialComplex"])
def test_create_using_calls_a_class(cls):
    assert_same(lambda M: type(M.empty_hypergraph(create_using=getattr(M, cls))).__name__)
    assert_same(lambda M: type(M.empty_hypergraph(default=getattr(M, cls))).__name__)
    assert_same(lambda M: sorted(M.trivial_hypergraph(3, create_using=getattr(M, cls)).nodes))


def test_from_hyperedge_list_fills_a_simplicial_complex():
    assert_same(lambda M: M.from_hyperedge_list([[1, 2, 3]], create_using=M.SimplicialComplex).num_edges)
    assert_same(
        lambda M: M.from_hyperedge_list([[1, 2, 3]], create_using=M.SimplicialComplex, max_order=1).num_edges
    )


def test_readers_fill_create_using():
    assert_same(lambda M: members(M.parse_bipartite_edgelist(["a e", "b e"], create_using=M.Hypergraph([[1]]))))
    assert_same(lambda M: members(M.from_hyperedge_dict({"a": [1, 2]}, create_using=M.Hypergraph([[5]]))))


# Constructors read every add_edges_from format.


@pytest.mark.parametrize(
    "data",
    [
        [[1, 2], [3]],
        [([1, 2], {"c": 1})],
        [([1, 2], "e", {"c": 1})],
        {"a": [1, 2], "b": [2]},
    ],
)
def test_hypergraph_constructor_formats(data):
    assert_same(lambda M: (members(M.Hypergraph(data)), M.Hypergraph(data).edges.attrs.asdict()))
    assert_same(lambda M: members(M.from_hyperedge_list(data)) if isinstance(data, list) else None)


def test_dihypergraph_constructor_reads_attr_format():
    assert_same(lambda M: M.DiHypergraph([(([1], [2]), {"c": 1})]).edges.dimembers(0))


# Stats re-parametrize from the arguments given, as XGI's IDStat.__call__ does.


def _attr_graph(M):
    H = M.Hypergraph()
    H.add_edges_from([([1, 2], {"c": 1, "w": 2}), ([2, 3], {})])
    return H


def test_edge_attrs_stat():
    assert_same(lambda M: _attr_graph(M).edges.attrs.asdict())
    assert_same(lambda M: _attr_graph(M).edges.attrs("c").asdict())
    assert_same(lambda M: _attr_graph(M).edges.attrs("c", missing=0).asdict())
    assert_same(lambda M: _attr_graph(M).edges.attrs(attr="c", missing=0)().asdict())
    assert_same(lambda M: _attr_graph(M).edges.order(degree=1).asdict())
    assert_same(lambda M: _attr_graph(M).edges.order(degree=1)().asdict())


def test_node_stat_recall_replaces_the_arguments():
    def run(M):
        H = _attr_graph(M)
        H.add_edge([1, 2, 3])
        return (
            H.nodes.degree(order=1).asdict(),
            H.nodes.degree(order=1)(weight="w").asdict(),
            H.nodes.attrs("c", missing=-1).asdict(),
        )

    assert_same(run)


def test_neighbors_take_s():
    def run(M):
        H = M.Hypergraph([[1, 2, 3], [2, 3, 4], [5]])
        return (
            {s: H.nodes.neighbors(2, s=s) for s in (0, 1, 2, 3)},
            {s: H.edges.neighbors(0, s=s) for s in (0, 1, 2, 3)},
        )

    assert_same(run)


# Smaller signature fixes.


def test_clear_keeps_the_edge_counter():
    def run(M):
        H = M.Hypergraph([[1, 2], [3]])
        H["name"] = "x"
        H.clear(remove_net_attr=False)
        H.add_edge([4])
        return list(H.edges), list(H.nodes)

    assert_same(run)


def test_simplicial_node_view_is_callable():
    assert_same(lambda M: list(M.SimplicialComplex([[1, 2, 3], [4]]).nodes([4, 1])))
    assert_same(lambda M: M.SimplicialComplex([[1, 2]]).nodes([9]))


def test_random_layout_center():
    for M in (xgi, hr):
        pos = M.random_layout(M.Hypergraph([[1, 2]]), center=[10, 20], seed=1)
        assert all(10 <= x < 11 and 20 <= y < 21 for x, y in pos.values())
    assert_same(lambda M: M.random_layout(M.Hypergraph([[1, 2]]), center=[1, 2, 3]))


def test_network_arguments_take_xgi_keywords():
    assert_same(lambda M: M.density(H=M.Hypergraph([[1, 2]])))
    assert_same(lambda M: M.complete_hypergraph(N=4, order=2).num_edges)
    assert_same(lambda M: M.equal(H1=M.Hypergraph([[1]]), H2=M.Hypergraph([[1]])))
