"""Prepare, plan and describe a release of the core crate.

    python3 -m tools.release prepare [X.Y.Z] [--date YYYY-MM-DD]
    python3 -m tools.release plan
    python3 -m tools.release notes X.Y.Z

`prepare` makes the release commit's changes: the version in Cargo.toml (and
the python crate's requirement on the core crate) and Cargo.lock, the date on
the version's CHANGELOG.md section, and the row in the README's "Versions and
XGI" table. Without a version it takes the version in Cargo.toml, or the
smallest one the Conventional Commits since the last release need
(tools/commits.py), whichever is larger. Merging that commit to main is what
releases it.

`plan` is run by .github/workflows/release.yml on every push to main. It
decides whether the version in Cargo.toml is to be published: only when its
CHANGELOG.md section is dated and crates.io does not have it yet. It writes
`publish`, `version` and `xgi` to $GITHUB_OUTPUT when that is set.

`notes` prints the GitHub release notes of a version: its CHANGELOG.md section,
and the attribution to XGI.
"""

from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import subprocess
import sys
import tomllib
import urllib.error
import urllib.request
from pathlib import Path

from tools import commits
from tools.check_release import changelog_section

ROOT = Path(__file__).resolve().parent.parent
CRATE = "hypergraph-rs"
# crates.io's sparse index: one JSON line per published version. No API token,
# no rate limit that a release workflow could hit.
INDEX_URL = "https://index.crates.io/hy/pe/hypergraph-rs"
PYTHON_CRATE = ROOT / "crates/hypergraph-rs-python/Cargo.toml"
DATED = re.compile(r"## \[(?P<version>\d+\.\d+\.\d+)\] - \d{4}-\d{2}-\d{2}")


def xgi_version() -> str:
    pin = tomllib.loads((ROOT / "compat/upstream_tests.toml").read_text())
    return pin["xgi_version"]


def published_versions() -> set[str]:
    request = urllib.request.Request(
        INDEX_URL, headers={"User-Agent": "hypergraph-rs release workflow"}
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            body = response.read().decode()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return set()
        raise
    return {json.loads(line)["vers"] for line in body.splitlines() if line.strip()}


def set_version(version: str) -> None:
    """Write `version` into the workspace and the python crate's requirement."""
    path = ROOT / "Cargo.toml"
    text = path.read_text()
    head, sep, rest = text.partition("[workspace.package]")
    rest, n = re.subn(r'(?m)^version = "[^"]*"', f'version = "{version}"', rest, count=1)
    if not sep or n != 1:
        raise SystemExit("release: no version in [workspace.package] of Cargo.toml")
    path.write_text(head + sep + rest)

    text = PYTHON_CRATE.read_text()
    text, n = re.subn(
        r'(hypergraph-rs = \{ path = "\.\./hypergraph-rs", version = ")[^"]*(")',
        rf"\g<1>{version}\g<2>",
        text,
    )
    if n != 1:
        raise SystemExit(f"release: no requirement on the core crate in {PYTHON_CRATE}")
    PYTHON_CRATE.write_text(text)

    subprocess.run(
        ["cargo", "update", "--workspace"], cwd=ROOT, check=True
    )


def date_changelog(version: str, date: str, xgi: str) -> None:
    """Give `version` its dated heading, renaming the unreleased section if need be."""
    path = ROOT / "CHANGELOG.md"
    lines = path.read_text().splitlines(keepends=True)
    for i, line in enumerate(lines):
        if not line.startswith("## ["):
            continue
        m = re.match(r"## \[(?P<old>[^\]]+)\](?: - (?P<when>\S+))?", line)
        if m is None or (m["when"] and m["when"] != "unreleased" and m["old"] != version):
            # The newest section is a dated, other release: nothing is unreleased.
            raise SystemExit(f"release: CHANGELOG.md has no unreleased section for {version}")
        if m["when"] and m["when"] != "unreleased":
            raise SystemExit(f"release: CHANGELOG.md already dates {version} ({m['when']})")
        lines[i] = f"## [{version}] - {date}\n"
        break
    else:
        raise SystemExit("release: CHANGELOG.md has no version sections")
    path.write_text("".join(lines))
    _, body = changelog_section(path.read_text(), version)
    if f"Mirrors XGI {xgi}." not in body:
        raise SystemExit(
            f"release: the {version} section of CHANGELOG.md does not say 'Mirrors XGI {xgi}.'"
        )


def add_readme_row(version: str, xgi: str) -> None:
    path = ROOT / "README.md"
    text = path.read_text()
    header = "| hypergraph-rs | Mirrors XGI | On crates.io |\n| --- | --- | --- |\n"
    if header not in text:
        raise SystemExit("release: README.md has no 'Versions and XGI' table")
    if re.search(rf"^\| {re.escape(version)} \|", text, re.MULTILINE):
        return
    path.write_text(text.replace(header, f"{header}| {version} | {xgi} | yes |\n", 1))


def cmd_prepare(args: argparse.Namespace) -> int:
    since = commits.last_release_tag()
    floor, change, reasons = commits.required(since)
    current = commits.crate_version()
    version = args.version or max(current, floor, key=commits.as_tuple)
    if commits.as_tuple(version) < commits.as_tuple(floor):
        for reason in reasons:
            print(f"  {reason}", file=sys.stderr)
        raise SystemExit(
            f"release: the commits since {since} make a {commits.LEVEL_NAMES[change]} "
            f"change and need at least {floor}, not {version}"
        )
    if commits.as_tuple(version) <= commits.as_tuple(since.removeprefix("v")):
        raise SystemExit(f"release: {version} is not after the last release, {since}")
    if commits.as_tuple(version) < commits.as_tuple(current):
        raise SystemExit(
            f"release: Cargo.toml already has {current}; a release cannot lower it to {version}"
        )
    xgi = xgi_version()
    date = args.date or datetime.date.today().isoformat()
    # The changelog first: it is the step that refuses most often, and it
    # leaves nothing half-written when it does.
    date_changelog(version, date, xgi)
    add_readme_row(version, xgi)
    if version != current:
        set_version(version)
    print(f"release: prepared {version} (XGI {xgi}), dated {date}. Commit it as")
    print(f"  chore(release): hypergraph-rs {version} (XGI {xgi})")
    return 0


def cmd_plan(args: argparse.Namespace) -> int:
    version = commits.crate_version()
    xgi = xgi_version()
    heading, _ = changelog_section((ROOT / "CHANGELOG.md").read_text(), version)
    if heading is None or not DATED.fullmatch(heading.strip()):
        publish, why = False, f"{version} is not dated in CHANGELOG.md, so it is unreleased"
    elif version in published_versions():
        publish, why = False, f"{version} is already on crates.io"
    else:
        publish, why = True, f"{version} is dated in CHANGELOG.md and not on crates.io"
        tag = subprocess.run(
            ["git", "ls-remote", "--tags", "origin", f"refs/tags/v{version}^{{}}"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.split()
        head = commits.git("rev-parse", "HEAD").strip()
        if tag and tag[0] != head:
            raise SystemExit(
                f"release: tag v{version} already exists at {tag[0][:9]}, not at HEAD "
                f"{head[:9]}; a published version must be built from its tag. Move or "
                "delete the tag by hand, or raise the version."
            )
    print(f"release: {'publish' if publish else 'nothing to publish'}: {why}")
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a") as f:
            f.write(f"publish={'true' if publish else 'false'}\n")
            f.write(f"version={version}\nxgi={xgi}\n")
    return 0


def cmd_notes(args: argparse.Namespace) -> int:
    heading, body = changelog_section((ROOT / "CHANGELOG.md").read_text(), args.version)
    if heading is None:
        raise SystemExit(f"release: CHANGELOG.md has no section for {args.version}")
    print(body.strip("\n"))
    print()
    print("---")
    print()
    print(
        f"hypergraph-rs is a Rust port of [XGI](https://github.com/xgi-org/xgi), and this "
        f"release mirrors XGI {xgi_version()}. XGI's license (3-clause BSD, with the Battelle "
        "Memorial Institute license of its tensor methods) ships with the crate as "
        "`LICENSE-XGI.md`. Every known difference from XGI is registered by id in "
        "`compat/divergences.toml`."
    )
    print()
    print(
        f"crates.io: https://crates.io/crates/{CRATE}/{args.version} · "
        f"docs: https://docs.rs/{CRATE}/{args.version}"
    )
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.partition("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    prepare = sub.add_parser("prepare", help="make the release commit's changes")
    prepare.add_argument("version", nargs="?")
    prepare.add_argument("--date", help="the release date (default: today)")
    prepare.set_defaults(run=cmd_prepare)
    plan = sub.add_parser("plan", help="decide whether main's version is to be published")
    plan.set_defaults(run=cmd_plan)
    notes = sub.add_parser("notes", help="print a version's GitHub release notes")
    notes.add_argument("version")
    notes.set_defaults(run=cmd_notes)
    args = parser.parse_args(argv)
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
