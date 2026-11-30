"""Check that a release tag records the XGI version the release mirrors.

    python3 tools/check_release.py vX.Y.Z

Run it after `git tag -a` and before `git push`; .github/workflows/release.yml
runs it before anything is published. It checks:

- the tag is annotated, and its subject is `hypergraph-rs X.Y.Z (XGI A.B)`,
  where A.B is `xgi_version` in compat/upstream_tests.toml;
- the core crate's version in Cargo.toml is X.Y.Z;
- CHANGELOG.md has a dated `## [X.Y.Z] - YYYY-MM-DD` section that says
  `Mirrors XGI A.B.`

Exit status 1 with one line per failure.
"""

from __future__ import annotations

import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def git(*args: str) -> str:
    return subprocess.run(
        ["git", *args], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout.strip()


def changelog_section(text: str, version: str) -> tuple[str | None, str]:
    """The heading line of `version`'s section and the section's body."""
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if line.startswith(f"## [{version}]"):
            body = []
            for rest in lines[i + 1 :]:
                if rest.startswith("## ["):
                    break
                body.append(rest)
            return line, "\n".join(body)
    return None, ""


def main(tag: str) -> list[str]:
    errors = []
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        return [f"{tag}: a release tag is vX.Y.Z"]
    version = tag[1:]

    pin = tomllib.loads((ROOT / "compat/upstream_tests.toml").read_text())
    xgi = pin["xgi_version"]

    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
    crate_version = cargo["workspace"]["package"]["version"]
    if crate_version != version:
        errors.append(f"Cargo.toml has version {crate_version}, the tag says {version}")

    try:
        kind = git("cat-file", "-t", f"refs/tags/{tag}")
    except subprocess.CalledProcessError:
        kind = None
    if kind is None:
        errors.append(f"there is no tag {tag}")
    elif kind != "tag":
        errors.append(f"{tag} is a lightweight tag; make it with git tag -a")
    else:
        subject = git("tag", "-l", "--format=%(contents:subject)", tag)
        expected = f"hypergraph-rs {version} (XGI {xgi})"
        if subject != expected:
            errors.append(f"the tag message is {subject!r}, expected {expected!r}")

    heading, body = changelog_section((ROOT / "CHANGELOG.md").read_text(), version)
    if heading is None:
        errors.append(f"CHANGELOG.md has no section for {version}")
    else:
        if not re.fullmatch(
            rf"## \[{re.escape(version)}\] - \d{{4}}-\d{{2}}-\d{{2}}", heading
        ):
            errors.append(f"CHANGELOG.md: {heading!r} has no release date")
        if f"Mirrors XGI {xgi}." not in body:
            errors.append(
                f"CHANGELOG.md: the {version} section does not say 'Mirrors XGI {xgi}.'"
            )
    return errors


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    problems = main(sys.argv[1])
    for problem in problems:
        print(f"check_release: {problem}", file=sys.stderr)
    sys.exit(1 if problems else 0)
