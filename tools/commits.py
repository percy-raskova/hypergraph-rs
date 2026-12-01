"""Conventional Commits for hypergraph-rs: lint messages and work out the version they need.

    python3 tools/commits.py lint --title "feat(stats): ..." --range origin/main..HEAD
    python3 tools/commits.py required [--since vX.Y.Z]
    python3 tools/commits.py check-version

Every pull request title and every commit on a pull request into main follows
Conventional Commits 1.0.0 (https://www.conventionalcommits.org/en/v1.0.0/):

    <type>[(<scope>)][!]: <description>

    [body]

    [BREAKING CHANGE: <what breaks>]

`lint` checks the PR title and the non-merge commits of a range. `required`
reads the conventional commits since the newest release tag and prints the
smallest version they allow. `check-version` fails when the version in
Cargo.toml is smaller than that, or has no section in CHANGELOG.md: a pull
request that breaks something has to raise the version in the same change.

Commits from before Conventional Commits were enforced (most of 0.4.0's) do not
parse and are skipped by `required`; cargo-semver-checks still compares the
public API with crates.io, and the changelog says what broke.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The types of the Angular convention, which commitlint's config-conventional
# also uses. Only feat, fix and perf, and anything marked breaking, ask for a
# release; the rest change no published behaviour.
TYPES = (
    "feat",
    "fix",
    "perf",
    "refactor",
    "docs",
    "test",
    "build",
    "ci",
    "chore",
    "revert",
    "style",
)
HEADER = re.compile(
    r"(?P<type>[a-z]+)"
    r"(?:\((?P<scope>[a-z0-9][a-z0-9_./-]*)\))?"
    r"(?P<breaking>!)?"
    r": (?P<description>\S.*)"
)
BREAKING_FOOTER = re.compile(r"^BREAKING[ -]CHANGE: \S", re.MULTILINE)
MAX_HEADER = 100

NONE, PATCH, MINOR, MAJOR = 0, 1, 2, 3
LEVEL_NAMES = {NONE: "none", PATCH: "patch", MINOR: "minor", MAJOR: "major"}


@dataclass(frozen=True)
class Parsed:
    type: str
    scope: str | None
    breaking: bool
    description: str


def parse(message: str) -> Parsed | None:
    """The conventional header of `message`, or None when it is not one."""
    header, _, body = message.partition("\n")
    m = HEADER.fullmatch(header.rstrip())
    if m is None or m["type"] not in TYPES:
        return None
    return Parsed(
        type=m["type"],
        scope=m["scope"],
        breaking=bool(m["breaking"]) or bool(BREAKING_FOOTER.search(body)),
        description=m["description"],
    )


def problems(message: str) -> list[str]:
    """Why `message` is not a conventional commit; empty when it is one."""
    header = message.partition("\n")[0].rstrip()
    out = []
    if header.startswith(("fixup!", "squash!", "amend!")):
        return [f"{header!r}: squash the fixup before merging"]
    m = HEADER.fullmatch(header)
    if m is None:
        out.append(
            f"{header!r}: the header is not '<type>[(<scope>)][!]: <description>'"
        )
    elif m["type"] not in TYPES:
        out.append(f"{header!r}: type {m['type']!r} is not one of {', '.join(TYPES)}")
    if len(header) > MAX_HEADER:
        out.append(f"{header[:40]!r}...: the header is longer than {MAX_HEADER} characters")
    lines = message.splitlines()
    if len(lines) > 1 and lines[1].strip():
        out.append(f"{header!r}: leave a blank line between the header and the body")
    return out


def level(parsed: Parsed) -> int:
    """The change level a commit asks for, in Semantic Versioning terms."""
    if parsed.breaking:
        return MAJOR
    if parsed.type == "feat":
        return MINOR
    if parsed.type in ("fix", "perf"):
        return PATCH
    return NONE


def bump(version: str, change: int) -> str:
    """The smallest version after `version` that a change of level `change` allows.

    Cargo reads 0.x.y as x being the major version: a breaking change raises
    the minor, and a new feature or a fix the patch (Cargo book, "SemVer
    Compatibility").
    """
    major, minor, patch = (int(part) for part in version.split("."))
    if change == NONE:
        return version
    if major == 0:
        if change == MAJOR:
            return f"0.{minor + 1}.0"
        return f"0.{minor}.{patch + 1}"
    if change == MAJOR:
        return f"{major + 1}.0.0"
    if change == MINOR:
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def as_tuple(version: str) -> tuple[int, int, int]:
    major, minor, patch = (int(part) for part in version.split("."))
    return major, minor, patch


def git(*args: str) -> str:
    return subprocess.run(
        ["git", *args], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout


def messages(rev_range: str) -> list[tuple[str, str]]:
    """(sha, message) of each non-merge commit in `rev_range`, oldest first."""
    raw = git("log", "--no-merges", "--reverse", "--format=%H%x00%B%x1e", rev_range)
    out = []
    for record in raw.split("\x1e"):
        record = record.strip("\n")
        if record:
            sha, _, message = record.partition("\x00")
            out.append((sha, message.strip("\n")))
    return out


def last_release_tag() -> str:
    """The newest vX.Y.Z tag reachable from HEAD."""
    return git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*.[0-9]*.[0-9]*", "HEAD").strip()


def crate_version() -> str:
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
    return cargo["workspace"]["package"]["version"]


def required(since: str) -> tuple[str, int, list[str]]:
    """The smallest version the commits since tag `since` allow, their level, and why."""
    change, reasons, skipped = NONE, [], 0
    for sha, message in messages(f"{since}..HEAD"):
        parsed = parse(message)
        if parsed is None:
            skipped += 1
            continue
        this = level(parsed)
        if this > NONE:
            reasons.append(f"{LEVEL_NAMES[this]:5} {sha[:9]} {message.partition(chr(10))[0]}")
        change = max(change, this)
    if skipped:
        reasons.append(f"({skipped} commits since {since} are not conventional and were skipped)")
    return bump(since.removeprefix("v"), change), change, reasons


def cmd_lint(args: argparse.Namespace) -> int:
    errors = []
    if args.title is not None:
        errors += [f"PR title: {p}" for p in problems(args.title)]
    if args.range:
        for sha, message in messages(args.range):
            errors += [f"commit {sha[:9]}: {p}" for p in problems(message)]
    for error in errors:
        print(f"commits: {error}", file=sys.stderr)
    if errors:
        print(
            "commits: see CONTRIBUTING.md, 'Commit messages' "
            "(https://www.conventionalcommits.org/en/v1.0.0/)",
            file=sys.stderr,
        )
    return 1 if errors else 0


def cmd_required(args: argparse.Namespace) -> int:
    since = args.since or last_release_tag()
    version, change, reasons = required(since)
    for reason in reasons:
        print(reason, file=sys.stderr)
    print(f"since {since}: {LEVEL_NAMES[change]} change, at least {version}", file=sys.stderr)
    print(version)
    return 0


def cmd_check_version(args: argparse.Namespace) -> int:
    since = args.since or last_release_tag()
    floor, change, reasons = required(since)
    current = crate_version()
    errors = []
    if as_tuple(current) < as_tuple(floor):
        errors.append(
            f"Cargo.toml has version {current}, but the commits since {since} "
            f"make a {LEVEL_NAMES[change]} change and need at least {floor}:"
        )
        errors += [f"  {reason}" for reason in reasons]
        errors.append(
            "  raise `version` in the root Cargo.toml (and the python crate's "
            "dependency on the core crate) and open its section in CHANGELOG.md"
        )
    if as_tuple(current) > as_tuple(since.removeprefix("v")):
        changelog = (ROOT / "CHANGELOG.md").read_text()
        if not re.search(rf"^## \[{re.escape(current)}\]", changelog, re.MULTILINE):
            errors.append(f"CHANGELOG.md has no section for {current}")
    for error in errors:
        print(f"commits: {error}", file=sys.stderr)
    if not errors:
        print(f"commits: version {current} covers every change since {since} (needs {floor})")
    return 1 if errors else 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.partition("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    lint = sub.add_parser("lint", help="check a PR title and the commits of a range")
    lint.add_argument("--title")
    lint.add_argument("--range", help="a git range, such as origin/main..HEAD")
    lint.set_defaults(run=cmd_lint)
    req = sub.add_parser("required", help="print the smallest version the commits allow")
    req.add_argument("--since", help="a release tag (default: the newest one)")
    req.set_defaults(run=cmd_required)
    check = sub.add_parser("check-version", help="the Cargo.toml version covers the commits")
    check.add_argument("--since", help="a release tag (default: the newest one)")
    check.set_defaults(run=cmd_check_version)
    args = parser.parse_args(argv)
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
