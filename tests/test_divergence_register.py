"""The shipped divergence register must be complete, unique, and in-taxonomy."""

import pathlib
import tomllib

from tools.taxonomy import CLASSES

ROOT = pathlib.Path(__file__).parent.parent
FIELDS = {"id", "api", "ours", "xgi", "class", "reason"}

EVIDENCE_DIR = ROOT / "docs" / "superpowers" / "specs" / "evidence"
EVIDENCE_DOC = EVIDENCE_DIR / "2026-07-30-divergence-register-measurement.md"
"""The first measurement, against XGI 0.10.2: the text of every entry the XGI 1.1 pass kept."""
PASS_DOC = EVIDENCE_DIR / "2026-11-21-xgi-1-1-register-pass.md"
"""The re-measurement against XGI 1.1 (the 0.3.0 close): the text of every entry it reworded or added."""
AUDIT_DOC = EVIDENCE_DIR / "2026-11-30-parity-audit-fixes.md"
"""The 2026-11-30 parity audit's fixes: the text of every entry it reworded or added. It wins over PASS_DOC."""
SIGNATURE_DOC = EVIDENCE_DIR / "2026-11-30-signature-parity.md"
"""The 2026-11-30 signature-parity pass: the text of every entry it added. It wins over AUDIT_DOC."""
STATS_DOC = EVIDENCE_DIR / "2026-11-30-stats-parity.md"
"""The 2026-11-30 stats pass: the text of every entry it reworded or added. It wins over SIGNATURE_DOC."""
SIMPLICIAL_DOC = EVIDENCE_DIR / "2026-12-01-simplicial-parity.md"
"""The 2026-12-01 SimplicialComplex pass: the text of every entry it added. It wins over STATS_DOC."""
HIF_DOC = EVIDENCE_DIR / "2026-12-01-hif-and-utils-parity.md"
"""The 2026-12-01 HIF and utilities pass: the text of every entry it reworded or added. It wins over
SIMPLICIAL_DOC."""
CONVERT_DOC = EVIDENCE_DIR / "2026-12-01-convert-parity.md"
"""The 2026-12-01 convert pass: the text of every entry it reworded or added. It wins over HIF_DOC."""
LINALG_DOC = EVIDENCE_DIR / "2026-12-01-linalg-centrality-parity.md"
"""The 2026-12-01 linalg and centrality pass: the text of every entry it added. It wins over CONVERT_DOC."""
GENERATORS_DOC = EVIDENCE_DIR / "2026-12-01-generators-parity.md"
"""The 2026-12-01 generators pass: the text of every entry it reworded or added. It wins over LINALG_DOC."""
OVERFLOW_DOC = EVIDENCE_DIR / "2026-12-01-combinatorics-overflow.md"
"""The 2026-12-01 combinatorics overflow pass: the text of the entry it added. It wins over GENERATORS_DOC."""
ATTRIBUTE_DOC = EVIDENCE_DIR / "2026-12-01-attribute-store.md"
"""The 2026-12-01 attribute-store pass: the text of the entries it reworded. It wins over OVERFLOW_DOC."""
SIMPLICIALITY_DOC = EVIDENCE_DIR / "2026-12-01-simpliciality-exact.md"
"""The 2026-12-01 exact simpliciality pass: the text of the entry it added. It wins over ATTRIBUTE_DOC."""
LAYOUT_DOC = EVIDENCE_DIR / "2026-12-01-layout-parity.md"
"""The 2026-12-01 layout pass: the text of the entries it reworded or added. It wins over SIMPLICIALITY_DOC."""
RETURN_TYPES_DOC = EVIDENCE_DIR / "2026-12-01-return-types-parity.md"
"""The 2026-12-01 return-types pass: the text of the entries it reworded or added. It wins over LAYOUT_DOC."""
DRAWING_DOC = EVIDENCE_DIR / "2026-12-01-drawing-parity.md"
"""The 2026-12-01 drawing pass: it retired D39 and touched no other entry."""
LOADERS_DOC = EVIDENCE_DIR / "2026-12-01-online-loaders-parity.md"
"""The 2026-12-01 online-loaders pass: the text of the entries it reworded or added. It wins over RETURN_TYPES_DOC."""
VIEW_QUERIES_DOC = EVIDENCE_DIR / "2026-12-02-view-queries-parity.md"
"""The 2026-12-02 view-queries pass: the text of the entries it reworded or added. It wins over PASS_DOC (D40)."""
CONNECTIVITY_DOC = EVIDENCE_DIR / "2026-12-02-directed-connectivity-parity.md"
"""The 2026-12-02 directed-connectivity pass: the text of the entries it added."""
ID_VALIDATION_DOC = EVIDENCE_DIR / "2026-12-02-id-validation-parity.md"
"""The 2026-12-02 id-validation pass: the text of the entry it reworded. It wins over PASS_DOC (D7)."""
DOC_EXAMPLES_DOC = EVIDENCE_DIR / "2026-12-02-doc-examples-parity.md"
"""The 2026-12-02 documentation-examples pass: the text of the entry it reworded. It wins over GENERATORS_DOC (D43)."""
INTERNAL_DICTS_DOC = EVIDENCE_DIR / "2026-12-02-internal-dicts.md"
"""The 2026-12-02 internal-dicts pass: the text of the entries it reworded and added. It wins over
ATTRIBUTE_DOC (D27)."""
VIEW_PICKLING_DOC = EVIDENCE_DIR / "2026-12-02-view-pickling.md"
"""The 2026-12-02 view-pickling pass: the text of the entry it added."""
REVIEW_DOC = EVIDENCE_DIR / "2026-12-02-register-review.md"
"""The 2026-12-02 register review: the text of the entries it reworded and added. It wins over the documents
that measured D19, D41, D52, D55, D75 and D84 first."""

RETIRED = {
    "D2", "D3", "D4", "D11", "D14", "D17", "D20", "D21", "D22", "D23", "D24", "D25", "D26", "D28", "D29",
    "D30", "D31", "D33", "D34", "D36", "D37", "D38", "D39", "D49", "REV-1", "REV-2",
}
"""Entries retired because XGI 1.1 now agrees with the library: D11, D14 and D17 by the XGI 1.1 pass, D34
(cleanup's return value) by the 2026-11-30 parity audit, D26 (stats froze their ids), D29 (stat docstrings)
and D49 (stat arguments bound eagerly) by the 2026-11-30 stats pass. D38 (the classes could not be
subclassed) was a binding gap rather than an XGI change; the 2026-12-01 SimplicialComplex pass closed it. The
2026-12-01 HIF and utilities pass closed D2 (missing ids quoted with repr) and D3 and D4 (which edge ids advance
the counter), also in the binding. The 2026-12-01 attribute-store pass closed D20 (cleanup stamped no label),
D22 (a DiHypergraph edge moved when its attributes changed), D23 (attributes stored as JSON), D31 (a union
merge stored a list) and D33 (a write to H.nodes[n] was lost), all binding gaps. The 2026-12-01 stat-caching
pass closed D28 (a network made a new view, and a view a new stat, on each access), also a binding gap. The
2026-12-01 layout pass closed D21 (bipartite_spring_layout was not force-directed) by porting XGI's layouts. The
2026-12-01 return-types pass closed D24 (powerset was a list), D25 (connected_components was a list), D36 (the
matrices were float64) and D37 (katz_centrality gave Python floats, intersection_profile a csr_array) by
returning XGI's types. The 2026-12-01 drawing pass closed D39 (draw_nodes and draw_hyperedges were aliases of a
scene-graph draw) by porting XGI's drawing functions. The 2026-12-02 register review closed D30 (the configuration
model dropped stubs) by porting XGI's algorithm, and REV-1 and REV-2 (is_uniform and max_edge_order on empty
edges) by giving XGI's -1."""

# Shipped entries with no evidence block to compare text against. D39 (draw/draw_nodes/draw_hyperedges
# return shape) was one, found after the first evidence document froze; the drawing pass retired it.
NO_EVIDENCE_COUNTERPART: set[str] = set()


def _register() -> list[dict]:
    with (ROOT / "compat" / "divergences.toml").open("rb") as fh:
        return tomllib.load(fh).get("divergence", [])


def _evidence_entries(doc: pathlib.Path = EVIDENCE_DOC) -> list[dict]:
    """Independently re-parse the 'Ready-to-paste TOML' block of an evidence
    document, the block that was copied into compat/divergences.toml.

    Re-deriving this from the source (rather than trusting the copy) is what
    lets a future silent paraphrase of a shipped entry be caught.
    """
    text = doc.read_text()
    heading = "### Ready-to-paste TOML"
    start = text.index(heading)
    fence_start = text.index("```toml", start) + len("```toml")
    fence_end = text.index("```", fence_start)
    block = text[fence_start:fence_end]
    return tomllib.loads(block).get("divergence", [])


def test_register_is_populated() -> None:
    """36 entries against XGI 0.10.2 (34 measured in the first evidence
    document, plus D38 and D39 found after it froze); the XGI 1.1 pass retired
    3 and added 4; the 2026-11-30 parity audit retired 1 and added 1; the
    signature-parity pass added 5; the stats pass retired 3 and added 4; the
    SimplicialComplex pass retired 1 and added 7; the HIF and utilities pass
    retired 3 and added 5; the convert pass added 4; the linalg and
    centrality pass added 8; the generators pass added 7; the combinatorics
    overflow pass added 1; the attribute-store pass retired 5; the
    stat-caching pass retired 1; the exact simpliciality pass added 1; the
    layout pass retired 1 and added 1; the return-types pass retired 4 and
    added 1; the drawing pass retired 1; the online-loaders pass added 2;
    the view-queries pass added 1; the directed-connectivity pass added 2;
    the register review retired 3 and added 2; the internal-dicts pass added 2;
    the view-pickling pass added 1."""
    assert len(_register()) == 69, (
        "the measured register is 69 entries; a short register reads as "
        "complete when it is not"
    )


def test_every_class_is_in_the_closed_taxonomy() -> None:
    offenders = sorted(
        {e["class"] for e in _register() if e["class"] not in CLASSES}
    )
    assert offenders == [], f"off-taxonomy classes: {offenders}"


def test_ids_are_unique() -> None:
    ids = [e["id"] for e in _register()]
    assert len(ids) == len(set(ids)), "duplicate divergence ids"


def test_no_entry_has_unknown_or_missing_fields() -> None:
    for entry in _register():
        extra = set(entry) - FIELDS
        assert extra == set(), f"{entry.get('id')}: unknown fields {sorted(extra)}"
        absent = FIELDS - set(entry)
        assert absent == set(), f"{entry.get('id')}: missing fields {sorted(absent)}"


def test_dead_register_entries_are_absent() -> None:
    """D1, D6, D8, D10, D15, D16 are resolved, Rust-only, or never register
    entries. Shipping them would claim differences that do not exist."""
    ids = {e["id"] for e in _register()}
    assert ids.isdisjoint({"D1", "D6", "D8", "D10", "D15", "D16"})


def test_evidence_document_yields_34_entries() -> None:
    """Guards against a truncated or unparseable extraction passing
    vacuously: an empty or short block would make the text-fidelity test
    below trivially pass by having nothing to compare."""
    assert len(_evidence_entries()) == 34


def test_retired_entries_are_absent() -> None:
    """XGI 1.1 agrees with the library on these; shipping them would claim a
    difference that no longer exists."""
    ids = {e["id"] for e in _register()}
    assert ids.isdisjoint(RETIRED)


def test_register_text_matches_the_evidence_documents_verbatim() -> None:
    """The register's whole value is that it is measured, not recalled.
    Every other test here pins SHAPE (count, taxonomy, uniqueness, fields);
    this one pins TEXT, so a future silent paraphrase of a shipped entry's
    api/ours/xgi/reason prose is caught. An entry the XGI 1.1 pass reworded or
    added must match that pass's block; every other kept entry must match the
    first measurement's block. Matched by id, not position."""
    first_by_id = {e["id"]: e for e in _evidence_entries()}
    pass_by_id = {e["id"]: e for e in _evidence_entries(PASS_DOC)}
    pass_by_id.update({e["id"]: e for e in _evidence_entries(AUDIT_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(SIGNATURE_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(STATS_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(SIMPLICIAL_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(HIF_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(CONVERT_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(LINALG_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(GENERATORS_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(OVERFLOW_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(ATTRIBUTE_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(SIMPLICIALITY_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(LAYOUT_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(RETURN_TYPES_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(DRAWING_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(LOADERS_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(VIEW_QUERIES_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(CONNECTIVITY_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(ID_VALIDATION_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(DOC_EXAMPLES_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(REVIEW_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(INTERNAL_DICTS_DOC)})
    pass_by_id.update({e["id"]: e for e in _evidence_entries(VIEW_PICKLING_DOC)})
    mismatches = []
    shipped_ids = set()
    # Bounded: one pass over the 69 shipped entries.
    for entry in _register():
        eid = entry["id"]
        shipped_ids.add(eid)
        if eid in pass_by_id:
            expected = pass_by_id[eid]
        elif eid in NO_EVIDENCE_COUNTERPART:
            continue
        elif eid in first_by_id:
            expected = first_by_id[eid]
        else:
            mismatches.append(f"{eid}: in no evidence document")
            continue
        if entry != expected:
            mismatches.append(f"{eid}: fields differ from the evidence document")
    for eid in sorted((set(first_by_id) | set(pass_by_id)) - shipped_ids - RETIRED):
        mismatches.append(f"{eid}: in an evidence document, missing from the shipped register")
    assert mismatches == [], "\n".join(mismatches)


def test_the_pass_names_every_entry_it_touched() -> None:
    """The XGI 1.1 pass's block holds exactly the reworded and new entries."""
    assert {e["id"] for e in _evidence_entries(PASS_DOC)} == {
        "D7", "D9", "D30", "D34", "D36", "D40", "D41", "D42", "D43"
    }


def test_the_audit_names_every_entry_it_touched() -> None:
    """The 2026-11-30 parity audit's block holds exactly its reworded and new entries."""
    assert {e["id"] for e in _evidence_entries(AUDIT_DOC)} == {"D43", "D44"}


def test_the_signature_pass_names_every_entry_it_touched() -> None:
    """The 2026-11-30 signature-parity pass's block holds exactly its new entries."""
    assert {e["id"] for e in _evidence_entries(SIGNATURE_DOC)} == {"D45", "D46", "D47", "D48", "D49"}


def test_the_stats_pass_names_every_entry_it_touched() -> None:
    """The 2026-11-30 stats pass's block holds exactly its reworded and new entries."""
    assert {e["id"] for e in _evidence_entries(STATS_DOC)} == {"D28", "D50", "D51", "D52", "D53"}


def test_the_simplicial_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 SimplicialComplex pass's block holds exactly its new entries."""
    assert {e["id"] for e in _evidence_entries(SIMPLICIAL_DOC)} == {
        "D54", "D55", "D56", "D57", "D58", "D59", "D60"
    }


def test_the_hif_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 HIF and utilities pass's block holds exactly its reworded and new entries."""
    assert {e["id"] for e in _evidence_entries(HIF_DOC)} == {
        "D5", "D23", "D41", "D61", "D62", "D63", "D64", "D65"
    }


def test_the_convert_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 convert pass's block holds exactly its reworded and new entries."""
    assert {e["id"] for e in _evidence_entries(CONVERT_DOC)} == {
        "D5", "D47", "D55", "D64", "D66", "D67", "D68", "D69"
    }


def test_the_linalg_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 linalg and centrality pass's block holds exactly its new entries."""
    assert {e["id"] for e in _evidence_entries(LINALG_DOC)} == {
        "D70", "D71", "D72", "D73", "D74", "D75", "D76", "D77"
    }


def test_the_generators_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 generators pass's block holds exactly the entries it reworded or added."""
    assert {e["id"] for e in _evidence_entries(GENERATORS_DOC)} == {
        "D43", "D78", "D79", "D80", "D81", "D82", "D83", "D84"
    }


def test_the_overflow_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 combinatorics overflow pass's block holds exactly its new entry."""
    assert {e["id"] for e in _evidence_entries(OVERFLOW_DOC)} == {"D85"}


def test_the_attribute_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 attribute-store pass's block holds exactly the entries it reworded."""
    assert {e["id"] for e in _evidence_entries(ATTRIBUTE_DOC)} == {"D27", "D50"}


def test_the_simpliciality_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 exact simpliciality pass's block holds exactly its new entry."""
    assert {e["id"] for e in _evidence_entries(SIMPLICIALITY_DOC)} == {"D86"}


def test_the_layout_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 layout pass's block holds exactly the entries it reworded or added."""
    assert {e["id"] for e in _evidence_entries(LAYOUT_DOC)} == {"D37", "D87"}


def test_the_return_types_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 return-types pass's block holds exactly the entries it reworded or added."""
    assert {e["id"] for e in _evidence_entries(RETURN_TYPES_DOC)} == {"D1-ripple", "D88"}


def test_the_drawing_pass_names_no_entry() -> None:
    """The 2026-12-01 drawing pass retired D39 and added or reworded nothing."""
    assert _evidence_entries(DRAWING_DOC) == []
    assert "D39" in RETIRED


def test_the_online_loaders_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-01 online-loaders pass reworded D69, added D89 and D90, and retired nothing."""
    assert {e["id"] for e in _evidence_entries(LOADERS_DOC)} == {"D69", "D89", "D90"}


def test_the_view_queries_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-02 view-queries pass reworded D40, added D91, and retired nothing."""
    assert {e["id"] for e in _evidence_entries(VIEW_QUERIES_DOC)} == {"D40", "D91"}


def test_the_directed_connectivity_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-02 directed-connectivity pass added D92 and D93, and reworded or retired nothing."""
    assert {e["id"] for e in _evidence_entries(CONNECTIVITY_DOC)} == {"D92", "D93"}


def test_the_id_validation_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-02 id-validation pass reworded D7, and added or retired nothing."""
    assert {e["id"] for e in _evidence_entries(ID_VALIDATION_DOC)} == {"D7"}


def test_the_doc_examples_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-02 documentation-examples pass reworded D43, and added or retired nothing."""
    assert {e["id"] for e in _evidence_entries(DOC_EXAMPLES_DOC)} == {"D43"}


def test_the_register_review_names_every_entry_it_touched() -> None:
    """The 2026-12-02 register review reworded D19, D41, D52, D55, D75 and D84 as upstream bugs, added D94
    and D95, and retired D30, REV-1 and REV-2."""
    entries = _evidence_entries(REVIEW_DOC)
    assert {e["id"] for e in entries} == {"D19", "D41", "D52", "D55", "D75", "D84", "D94", "D95"}
    assert {e["class"] for e in entries} == {"upstream-bug"}
    assert {"D30", "REV-1", "REV-2"} <= RETIRED


def test_the_internal_dicts_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-02 internal-dicts pass reworded D27, added D96 and D97, and retired nothing."""
    assert {e["id"] for e in _evidence_entries(INTERNAL_DICTS_DOC)} == {"D27", "D96", "D97"}


def test_the_view_pickling_pass_names_every_entry_it_touched() -> None:
    """The 2026-12-02 view-pickling pass added D98, an upstream bug, and reworded or retired nothing."""
    entries = _evidence_entries(VIEW_PICKLING_DOC)
    assert {e["id"] for e in entries} == {"D98"}
    assert {e["class"] for e in entries} == {"upstream-bug"}
