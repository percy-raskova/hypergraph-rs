"""The closed exclusion/divergence/partial-symbol taxonomy — one definition,
three registries.

The set was previously inline in tests/ported/test_gate_summary.py.
compat/exclusions.toml, compat/divergences.toml, and compat/partial_symbols.toml
are all validated against it, so the three files cannot drift into private
vocabularies.
"""

import re

CLASSES: frozenset[str] = frozenset(
    {
        "deferred-symbol",
        "core-gap",
        "binding-gap",
        "divergence",
        "float-parity",
        "upstream-private",
        "env",
        "upstream-bug",
        "out-of-scope",
    }
)

OWNER_PATTERN = re.compile(r"^later:(online-loaders|doc-examples)$")
"""Who clears an exclusion entry: a later plan of its own. The raise to XGI 1.1 (the plan of 2026-11-21 in plans/)
cleared every entry its tasks owned, so its task owners are no longer accepted, and the 2026-11-30 stats pass
cleared `later:stat-functions` the same way. An entry with no owner is a standing gap, and its reason says why."""
