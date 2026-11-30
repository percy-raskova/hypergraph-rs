#!/usr/bin/env python3
"""Audit call signatures against XGI: parameter names, positions and defaults.

`tools/audit_symbols.py` compares `__all__` and `tools/audit_methods.py` compares `dir()`: both see a
name, never how it is called. A function can be bound and still refuse `density(H=H)`, swallow an
unknown keyword into `**attr`, or default a flag the other way (`edges.maximal(strict=...)`). This
compares `inspect.signature` of every bound top-level function, the three class constructors, and
every public method present on both sides of the subjects `tools/audit_methods.py` builds.

A gap is `(subject, name, kind)`:

- `missing`: XGI has a parameter of this name and the library does not (a call naming it raises, or
  lands in `**kwargs`). `*args` and `**kwargs` count as parameters named `*args` / `**kwargs`.
- `position`: both have it, but at another positional index, or the library makes it keyword-only.
- `default`: both have it with a default, and the defaults differ.
- `required`: XGI gives it a default and the library requires it.
- `extra-required`: the library requires a parameter XGI does not have.
- `not-callable`: XGI's object can be called and the library's cannot.

A default the library cannot show (`...` in a PyO3 text signature) or an XGI default that is a
callable or an object without a stable repr is not compared. Registered in
`compat/signature_gaps.toml`; see `tests/test_signature_audit.py`.

Callers must call `tools.gen_manifest.require_xgi_target()` first: this only imports xgi to read
its signatures, it does not guard the version.
"""

import importlib
import inspect

from tools.audit_methods import subjects as method_subjects

_P = inspect.Parameter
_POSITIONAL = (_P.POSITIONAL_ONLY, _P.POSITIONAL_OR_KEYWORD)


def _signature(obj: object) -> inspect.Signature | None:
    try:
        return inspect.signature(obj)
    except (TypeError, ValueError):
        return None


def _key(p: inspect.Parameter) -> str:
    if p.kind is _P.VAR_POSITIONAL:
        return "*args"
    if p.kind is _P.VAR_KEYWORD:
        return "**kwargs"
    return p.name


def _comparable(value: object) -> bool:
    if value is _P.empty or value is Ellipsis:
        return False
    if callable(value):
        return False
    return isinstance(value, (type(None), bool, int, float, str, tuple, frozenset))


def compare(theirs: inspect.Signature, ours: inspect.Signature) -> set[tuple[str, str]]:
    """(name, kind) for every way `ours` cannot be called as `theirs` is."""
    t = [p for p in theirs.parameters.values() if p.name != "self"]
    o = [p for p in ours.parameters.values() if p.name != "self"]
    o_by = {_key(p): p for p in o}
    t_pos = [p.name for p in t if p.kind in _POSITIONAL]
    o_pos = [p.name for p in o if p.kind in _POSITIONAL]
    gaps: set[tuple[str, str]] = set()
    for p in t:
        k = _key(p)
        q = o_by.get(k)
        if q is None:
            gaps.add((k, "missing"))
            continue
        if p.kind in _POSITIONAL and (
            q.kind not in _POSITIONAL or o_pos.index(k) != t_pos.index(k)
        ):
            gaps.add((k, "position"))
        if p.default is not _P.empty and q.default is _P.empty and q.kind not in (
            _P.VAR_POSITIONAL,
            _P.VAR_KEYWORD,
        ):
            gaps.add((k, "required"))
        elif _comparable(p.default) and q.default is not Ellipsis and q.default is not _P.empty:
            if type(p.default) is not type(q.default) or p.default != q.default:
                gaps.add((k, "default"))
    t_names = {_key(p) for p in t}
    for q in o:
        if (
            _key(q) not in t_names
            and q.default is _P.empty
            and q.kind not in (_P.VAR_POSITIONAL, _P.VAR_KEYWORD)
        ):
            gaps.add((q.name, "extra-required"))
    return gaps


def _bound_functions() -> list[tuple[str, object, object]]:
    from tools.symbol_status import symbol_status

    xgi = importlib.import_module("xgi")
    hr = importlib.import_module("hypergraph_rs")
    status = symbol_status(hr, sorted(xgi.__all__))
    out = []
    for name in sorted(xgi.__all__):
        theirs = getattr(xgi, name)
        if status[name] != "bound":
            continue
        if inspect.isclass(theirs):
            out.append((f"{name}.__init__", getattr(hr, name), theirs.__init__))
        else:
            out.append((name, getattr(hr, name), theirs))
    return out


def _methods() -> list[tuple[str, object, object]]:
    out = []
    for label, ours, theirs in method_subjects():
        for name in sorted(dir(theirs)):
            if name.startswith("_") or not hasattr(ours, name):
                continue
            t = getattr(theirs, name)
            if not callable(t) or inspect.isclass(t):
                continue
            out.append((f"{label}.{name}", getattr(ours, name), t))
    return out


def subjects() -> list[tuple[str, object, object]]:
    """(label, ours, theirs) for every callable compared."""
    return _bound_functions() + _methods()


def _their_signature(obj: object) -> inspect.Signature | None:
    """An XGI stat (`H.nodes.degree`, `H.edges.attrs`) is a dispatcher whose own signature is
    `(*args, **kwargs)`; the parameters a call takes are those of its `func` after `(net, view)`."""
    func = getattr(obj, "func", None)
    if func is not None and type(obj).__module__.startswith("xgi.stats"):
        sig = inspect.signature(func)
        return sig.replace(parameters=list(sig.parameters.values())[2:])
    return _signature(obj)


def signature_gaps() -> set[tuple[str, str, str]]:
    """(subject, parameter, kind) for every difference found.

    Blind spot: a callable instance of a PyO3 class (a view or a stat called as `H.nodes(bunch)` or
    `H.nodes.degree(order=2)`) shows `(*args, **kwargs)`, as PyO3 gives its `__call__` slot no text
    signature; it is skipped, not passed. An object XGI can call and the library cannot gives the
    kind `not-callable`.
    """
    gaps: set[tuple[str, str, str]] = set()
    for label, ours, theirs in subjects():
        t = _their_signature(theirs)
        if t is None:
            continue
        if not callable(ours):
            gaps.add((label, "*", "not-callable"))
            continue
        if not (inspect.isroutine(ours) or inspect.isclass(ours)):
            continue
        o = _signature(ours)
        if o is None:
            gaps.add((label, "*", "no-signature"))
            continue
        gaps |= {(label, name, kind) for name, kind in compare(t, o)}
    return gaps


if __name__ == "__main__":
    from tools.gen_manifest import require_xgi_target

    require_xgi_target()
    for subject, name, kind in sorted(signature_gaps()):
        print(f"{subject}\t{name}\t{kind}")
