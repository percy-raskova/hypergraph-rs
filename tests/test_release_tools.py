# tests/test_release_tools.py
"""The Conventional Commits rules and the version arithmetic the release tooling relies on."""

import pytest

from tools import commits


@pytest.mark.parametrize(
    "message, type_, scope, breaking",
    [
        ("feat(stats): a moment stat", "feat", "stats", False),
        ("fix: the degree of an isolated node", "fix", None, False),
        ("feat(core)!: dual maps isolated nodes to empty edges", "feat", "core", True),
        ("refactor(io): readers take &str\n\nBREAKING CHANGE: the delimiter is a &str", "refactor", "io", True),
        ("fix(io): x\n\nBREAKING-CHANGE: y", "fix", "io", True),
        ("chore(release): hypergraph-rs 0.4.0 (XGI 1.1)", "chore", "release", False),
        ("ci(semver): retry the toolchain", "ci", "semver", False),
    ],
)
def test_parse(message: str, type_: str, scope: str | None, breaking: bool) -> None:
    parsed = commits.parse(message)
    assert parsed is not None
    assert (parsed.type, parsed.scope, parsed.breaking) == (type_, scope, breaking)
    assert commits.problems(message) == []


@pytest.mark.parametrize(
    "message",
    [
        "Parity batch 8: generators",
        "Fix typos in the docstrings",
        "feature: not a type",
        "feat(Stats): scopes are lower case",
        "feat:no space",
        "feat: ",
        "fixup! feat: something",
        "feat: header\nno blank line before the body",
        "feat: " + "x" * 100,
    ],
)
def test_problems(message: str) -> None:
    assert commits.problems(message)


def test_a_breaking_footer_must_open_its_line() -> None:
    parsed = commits.parse("fix: x\n\nThis is not a BREAKING CHANGE: it says so in prose")
    assert parsed is not None and not parsed.breaking


@pytest.mark.parametrize(
    "version, change, expected",
    [
        # Cargo reads 0.x as x being the major version.
        ("0.3.0", commits.MAJOR, "0.4.0"),
        ("0.3.0", commits.MINOR, "0.3.1"),
        ("0.3.0", commits.PATCH, "0.3.1"),
        ("0.3.2", commits.NONE, "0.3.2"),
        ("1.2.3", commits.MAJOR, "2.0.0"),
        ("1.2.3", commits.MINOR, "1.3.0"),
        ("1.2.3", commits.PATCH, "1.2.4"),
    ],
)
def test_bump(version: str, change: int, expected: str) -> None:
    assert commits.bump(version, change) == expected


def test_level() -> None:
    def level(message: str) -> int:
        parsed = commits.parse(message)
        assert parsed is not None
        return commits.level(parsed)

    assert level("docs: x") == commits.NONE
    assert level("perf: x") == commits.PATCH
    assert level("feat: x") == commits.MINOR
    assert level("docs!: x") == commits.MAJOR


def test_versions_compare_as_numbers() -> None:
    assert commits.as_tuple("0.10.0") > commits.as_tuple("0.9.9")
