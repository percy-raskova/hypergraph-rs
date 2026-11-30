"""Call signatures, audited against XGI.

`tools/audit_symbols.py` and `tools/audit_methods.py` compare names. A bound function that refuses
XGI's keyword (`density(H=H)` when the library named it `h`), swallows it into `**attr`
(`SimplicialComplex(incoming_data=...)`), or defaults a flag the other way (`maximal(strict=...)`)
passed both. `tools/audit_signatures.py` compares `inspect.signature` on both sides, and every
difference it finds must be registered in `compat/signature_gaps.toml`, both ways.
"""

import inspect
import pathlib
import tomllib

import pytest

from tools.audit_signatures import compare, signature_gaps, subjects
from tools.gen_manifest import require_xgi_target
from tools.taxonomy import CLASSES, OWNER_PATTERN

ROOT = pathlib.Path(__file__).parent.parent
FIELDS = {"subject", "name", "kind", "class", "reason", "owner"}
KINDS = {
    "missing",
    "position",
    "default",
    "required",
    "extra-required",
    "not-callable",
    "no-signature",
}


def load_gaps() -> list[dict]:
    with (ROOT / "compat" / "signature_gaps.toml").open("rb") as fh:
        return tomllib.load(fh).get("gap", [])


def covers(entry: dict, gap: tuple[str, str, str]) -> bool:
    subject, name, kind = gap
    return (
        entry["subject"] == subject
        and entry["kind"] == kind
        and entry["name"] in (name, "*")
    )


@pytest.fixture(scope="module")
def found() -> set[tuple[str, str, str]]:
    require_xgi_target()
    return signature_gaps()


def test_the_oracle_is_the_target() -> None:
    require_xgi_target()


def test_the_audit_covers_functions_constructors_and_methods() -> None:
    labels = {label for label, _, _ in subjects()}
    assert "density" in labels
    assert "Hypergraph.__init__" in labels
    assert "SimplicialComplex.__init__" in labels
    assert "Hypergraph.add_edges_from" in labels
    assert "Hypergraph.edges.maximal" in labels
    assert len(labels) > 200, len(labels)


def test_every_difference_is_registered(found) -> None:
    gaps = load_gaps()
    unregistered = {g for g in found if not any(covers(e, g) for e in gaps)}
    assert unregistered == set(), sorted(unregistered)


def test_no_registered_gap_is_stale(found) -> None:
    stale = [e for e in load_gaps() if not any(covers(e, g) for g in found)]
    assert stale == [], stale


def test_every_gap_is_well_formed() -> None:
    gaps = load_gaps()
    for gap in gaps:
        assert set(gap) - {"owner"} == FIELDS - {"owner"}, gap
        assert set(gap) <= FIELDS, gap
        assert gap["kind"] in KINDS, gap
        assert gap["class"] in CLASSES, gap
        assert gap["reason"].strip(), gap
        if "owner" in gap:
            assert OWNER_PATTERN.match(gap["owner"]), gap
    keys = [(g["subject"], g["name"], g["kind"]) for g in gaps]
    assert len(keys) == len(set(keys)), "a gap is registered twice"


# The comparison itself, on hand-made signatures.


def _sig(f) -> inspect.Signature:
    return inspect.signature(f)


def test_compare_flags_a_renamed_parameter() -> None:
    def theirs(H, order=None): ...
    def ours(h, order=None): ...

    assert compare(_sig(theirs), _sig(ours)) == {("H", "missing"), ("h", "extra-required")}


def test_compare_flags_position_default_and_required() -> None:
    def theirs(H, center=None, seed=None, strict=False): ...
    def ours(H, seed=None, center=None, strict=True): ...

    assert compare(_sig(theirs), _sig(ours)) == {
        ("center", "position"),
        ("seed", "position"),
        ("strict", "default"),
    }

    def required(H, seed): ...

    assert compare(_sig(lambda H, seed=None: None), _sig(required)) == {("seed", "required")}


def test_compare_treats_var_arguments_as_named_parameters() -> None:
    def theirs(H, path, **kwargs): ...
    def ours(H, path): ...

    assert compare(_sig(theirs), _sig(ours)) == {("**kwargs", "missing")}
    assert compare(_sig(theirs), _sig(theirs)) == set()


def test_compare_skips_defaults_it_cannot_compare() -> None:
    def theirs(H, dtype=dict, weight=lambda e: 1): ...
    def ours(H, dtype=None, weight=None): ...

    assert compare(_sig(theirs), _sig(ours)) == set()
