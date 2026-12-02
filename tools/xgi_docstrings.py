#!/usr/bin/env python3
"""Give every public callable bound from Rust XGI 1.1's docstring.

A function or method bound from Rust takes its ``__doc__`` from the Rust source, so it cannot be set from
Python. This tool writes XGI's docstring of each one to ``crates/hypergraph-rs-python/xgi-docs/<name>.txt``
(``<name>`` is ``Class.method`` or the function's name), which the Rust source includes with
``#[doc = include_str!("../xgi-docs/<name>.txt")]``. Each file is XGI's docstring as ``inspect.cleandoc``
gives it, followed by the register entries whose ``api`` names the callable, so ``help()`` shows what XGI's
shows and says where the library differs.

    python -m tools.xgi_docstrings            # write the files
    python -m tools.xgi_docstrings --check    # fail if a file is missing, stale or unused
    python -m tools.xgi_docstrings --annotate # add the include to each Rust item that lacks it

The installed xgi (1.1) is the oracle. XGI's docstrings are BSD-3-Clause (LICENSE-XGI.md).
"""

import argparse
import inspect
import pathlib
import re
import sys
import tomllib
import types

ROOT = pathlib.Path(__file__).parent.parent
DOCS = ROOT / "crates" / "hypergraph-rs-python" / "xgi-docs"
SRC = ROOT / "crates" / "hypergraph-rs-python" / "src"
CLASS_FILES = {"Hypergraph": "hypergraph.rs", "DiHypergraph": "dihypergraph.rs", "SimplicialComplex": "simplicial.rs"}
BUILTIN = (types.BuiltinFunctionType, types.MethodDescriptorType, types.ClassMethodDescriptorType)


def _rust_bound(obj) -> bool:
    return isinstance(obj, BUILTIN)


def callables() -> dict[str, str]:
    """``{name: XGI's docstring}`` for every public callable of XGI 1.1 that the library binds from Rust: a
    function of ``xgi.__all__``, or a method of one of the three network classes, named by the class that
    defines it in the library."""
    import hypergraph_rs as hr
    import xgi

    out = {}
    for name in sorted(xgi.__all__):
        theirs, ours = getattr(xgi, name), getattr(hr, name, None)
        if ours is None:
            continue
        if inspect.isclass(theirs) and inspect.isclass(ours):
            for attr in sorted(vars(theirs)) + sorted(a for a in dir(theirs) if a not in vars(theirs)):
                if attr.startswith("_") or attr in out:
                    continue
                desc = inspect.getattr_static(ours, attr, None)
                if not _rust_bound(desc):
                    continue
                owner = desc.__objclass__.__name__
                key = f"{owner}.{attr}"
                doc = getattr(getattr(xgi, owner, theirs), attr, None).__doc__
                if key not in out and doc:
                    out[key] = inspect.cleandoc(doc)
        elif _rust_bound(ours) and theirs.__doc__:
            out[name] = inspect.cleandoc(theirs.__doc__)
    return out


def _register_ids(name: str) -> list[str]:
    """The register entries whose ``api`` names the callable (its method name, for a method)."""
    word = name.rsplit(".", 1)[-1]
    with (ROOT / "compat" / "divergences.toml").open("rb") as fh:
        entries = tomllib.load(fh)["divergence"]
    pattern = re.compile(rf"(?<![\w.]){re.escape(word)}(?!\w)|\.{re.escape(word)}(?!\w)")
    ids = [e["id"] for e in entries if pattern.search(e["api"])]
    return sorted(ids, key=lambda i: (not i.startswith("D"), int(re.sub(r"\D", "", i) or 0)))


def text(name: str, doc: str) -> str:
    ids = _register_ids(name)
    note = (
        f"\n\nhypergraph-rs: where this differs from XGI 1.1, compat/divergences.toml says so in "
        + (", ".join(ids) if len(ids) < 2 else ", ".join(ids[:-1]) + " and " + ids[-1])
        + "."
        if ids
        else ""
    )
    return doc + note + "\n"


def write() -> None:
    DOCS.mkdir(exist_ok=True)
    want = {name: text(name, doc) for name, doc in callables().items()}
    for path in DOCS.glob("*.txt"):
        if path.stem not in want:
            path.unlink()
    for name, body in want.items():
        (DOCS / f"{name}.txt").write_text(body)
    print(f"wrote {len(want)} docstrings to {DOCS.relative_to(ROOT)}")


def check() -> int:
    want = {name: text(name, doc) for name, doc in callables().items()}
    have = {p.stem: p.read_text() for p in DOCS.glob("*.txt")}
    bad = sorted(n for n in want if have.get(n) != want[n]) + sorted(set(have) - set(want))
    rust = "".join(p.read_text() for p in SRC.glob("*.rs"))
    unused = sorted(n for n in want if f'include_str!("../xgi-docs/{n}.txt")' not in rust)
    for n in bad:
        print(f"xgi-docs/{n}.txt: missing, stale or unused; run python -m tools.xgi_docstrings")
    for n in unused:
        print(f"xgi-docs/{n}.txt: no Rust item includes it; run python -m tools.xgi_docstrings --annotate")
    return 1 if bad or unused else 0


def _item_start(lines: list[str], fn_line: int) -> int:
    """The first line of the attributes and doc comments above the ``fn`` on ``fn_line``."""
    i = fn_line
    while i > 0:
        prev = lines[i - 1].strip()
        if re.match(r"(#\[|//)", prev) or (prev and not prev.endswith(("{", "}", ";"))):
            i -= 1  # an attribute, a comment, or a line inside a multi-line attribute
        else:
            break
    return i


def annotate() -> int:
    missing = 0
    for name in callables():
        if "." in name:
            cls, fn = name.split(".")
            files = [SRC / CLASS_FILES[cls]]
            pattern = re.compile(rf"^    (?:pub(?:\(crate\))? )?fn {re.escape(fn)}\b")
        else:
            files, fn = sorted(SRC.glob("*.rs")), name
            pattern = re.compile(rf"^(?:pub(?:\(crate\))? )?fn {re.escape(fn)}\b")
        include = f'#[doc = include_str!("../xgi-docs/{name}.txt")]'
        hits = []
        for path in files:
            lines = path.read_text().splitlines(keepends=True)
            for i, line in enumerate(lines):
                if pattern.match(line):
                    start = _item_start(lines, i)
                    block = "".join(lines[start:i])
                    if "#[pyfunction]" in block or "." in name:
                        hits.append((path, i, start))
        if len(hits) != 1:
            print(f"{name}: {len(hits)} Rust items match; annotate by hand")
            missing += 1
            continue
        path, i, start = hits[0]
        lines = path.read_text().splitlines(keepends=True)
        if any(include in line for line in lines[start:i]):
            continue
        indent = re.match(r"\s*", lines[i]).group(0)
        for j in range(start, i):
            lines[j] = re.sub(r"^(\s*)///", r"\1//", lines[j])
        lines.insert(start, f"{indent}{include}\n")
        path.write_text("".join(lines))
    return 1 if missing else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--annotate", action="store_true")
    args = parser.parse_args()
    if args.check:
        return check()
    if args.annotate:
        return annotate()
    write()
    return 0


if __name__ == "__main__":
    sys.exit(main())
