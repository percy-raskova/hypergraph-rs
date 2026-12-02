# hypergraph_rs agent skill

This directory holds an agent skill that ships with the `hypergraph_rs`
Python package, as XGI ships one with `xgi`. AI coding assistants that read
the SKILL.md format (Claude Code, Codex, Cursor, Gemini CLI, and skill
managers) can find it once the package is installed.

## What it contains

- `SKILL.md`: the whole skill in one file. YAML frontmatter (name,
  description, when to use it), then the basics, the stats interface, the
  common mistakes, idiomatic patterns, and where hypergraph_rs differs from
  XGI. It follows XGI's own skill (`xgi/skill/SKILL.md`, BSD-3-Clause, by
  the XGI developers).
- `__init__.py`: `SKILL_DIR` and `SKILL_FILE`, the paths of this directory
  and of `SKILL.md`, so a tool can find the file from Python.

## How to use it

Point your agent at this directory, or at `SKILL.md`:

```python
import hypergraph_rs.skill

print(hypergraph_rs.skill.SKILL_FILE)
```

- Claude Code recognises the directory as a skill through the frontmatter
  of `SKILL.md`.
- Cursor: add a rule file at `.cursor/rules/hypergraph_rs.md` that says
  `Use the skill at <path>/skill/SKILL.md when working with hypergraph_rs.`
- Codex, Aider, Continue: pass the file as context, or name it in a rule
  file.

## Keeping it right

Every Python snippet in `SKILL.md` runs in the test suite
(`tests/test_skill.py`), so a change to the library that breaks one fails
the build. A snippet that needs the network is fenced as `python network`
and is not run.
