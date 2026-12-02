"""The agent skill shipped as ``hypergraph_rs.skill`` (XGI ships ``xgi.skill``): its files are
where ``SKILL_DIR`` and ``SKILL_FILE`` say, its frontmatter is what skill-aware tools read, and every
Python snippet in it runs, in order, against the library. A snippet fenced as ``python network``
needs the network and is not run."""

import os
import re
import subprocess
import sys

import pytest

import hypergraph_rs.skill as skill

FENCE = re.compile(r"^```([^\n]*)\n(.*?)^```", re.M | re.S)


def _text():
    return skill.SKILL_FILE.read_text(encoding="utf-8")


def _blocks(info):
    return [body for tag, body in FENCE.findall(_text()) if tag.strip() == info]


def test_the_paths_name_the_files():
    assert skill.SKILL_FILE == skill.SKILL_DIR / "SKILL.md"
    assert skill.SKILL_FILE.is_file() and (skill.SKILL_DIR / "README.md").is_file()
    assert skill.__all__ == ["SKILL_DIR", "SKILL_FILE"]


def test_the_frontmatter_names_and_describes_the_skill():
    text = _text()
    assert text.startswith("---\n")
    head = text.split("---\n", 2)[1]
    fields = dict(line.split(": ", 1) for line in head.strip().splitlines())
    assert set(fields) == {"name", "description", "version"}
    assert re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", fields["name"])
    assert 0 < len(fields["description"]) <= 1024 and "<" not in fields["description"]


def test_only_the_loader_is_left_out():
    assert _blocks("python network") == [
        'xgi.load_xgi_data("congress-bills")            # from the xgi-data repository (needs the network)\n'
    ]
    tags = {tag.strip() for tag, _ in FENCE.findall(_text())}
    assert tags == {"python", "python network"}


def test_every_snippet_runs(tmp_path):
    """The snippets build on each other, as a reader runs them; they run in a fresh interpreter, so
    the stat they register does not reach the other tests."""
    for module in ("matplotlib", "networkx", "pandas"):
        pytest.importorskip(module)
    blocks = _blocks("python")
    fences = sum(line.startswith("```") for line in _text().splitlines())
    assert fences == 2 * (len(blocks) + 1)  # every fence pairs up; one block needs the network
    script = tmp_path / "skill_snippets.py"
    script.write_text(
        "\n".join(f"# --- snippet {i}\n{body}" for i, body in enumerate(blocks)), encoding="utf-8"
    )
    env = dict(os.environ, MPLBACKEND="Agg", PYTHONWARNINGS="ignore")
    run = subprocess.run(
        [sys.executable, str(script)], cwd=tmp_path, env=env, capture_output=True, text=True
    )
    assert run.returncode == 0, run.stderr[-3000:]
