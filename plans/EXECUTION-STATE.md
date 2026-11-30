# hypergraph-rs — execution state

This file used to be a running handoff journal for the 2026-07 port program (Phases 0–10, R, I,
lineage reconciliation). That journal went stale: it named a local checkout path, a
`conformance-lineage` branch that no longer exists, session and workflow run ids that cannot be
resumed, and a "no remote" state that ended when the repo moved to GitHub. It was retired on
2026-11-30.

The live state of the project is the repository itself: `main`, its open pull requests, and the
`feat/*` branches. This file now holds only what other documents cite and what is not recorded
anywhere else. Do not add progress notes here; put them in the pull request or the plan for the
work.

## Standing constraints

- **No publishing.** No crates.io, PyPI, npm, twine, `gh release` or `wasm-pack publish`. Build,
  `--dry-run`, pack and smoke only. Publishing is the owner's decision. (Cited by
  `pyproject.toml` and `docs/superpowers/`.)
- **Babylon consumes the Python package** as an opt-in uv dependency group. If `pyproject.toml`
  gains Python dependencies or changes `requires-python`, babylon's CI metadata stub must change
  with it. Do not rename the distribution (`hypergraph-rs`) or the module (`hypergraph_rs`)
  without a paired babylon change. Last verified 2026-07-22.

## Where the reconciliation record lives

The `conformance-lineage` branch was folded into `main` on 2026-07-22 and then deleted. Its
divergence register (D1–D17) and the rulings on each conflict are in `plans/reconciliation-plan.md`
§2 ("Rulings ledger"). The conformance harness it carried is on `main` under
`crates/hypergraph-rs/conformance/` and `crates/hypergraph-rs/tests/conformance/`.

## Historical record

The full journal, including the phase table, the parked review advisories, the Phase I owner
decisions D-I1–D-I4 and the C9 next steps as they stood on 2026-07-22, is in git history:

    git show a4c5ce8:plans/EXECUTION-STATE.md

`plans/BABYLON-RUST-MIGRATION-DOCTRINE.md` cites sections of that text ("UPDATE 6", "Babylon as it
actually exists on dev"); read them at that commit. Nothing in it has been re-checked against the
current `main`, so treat its open items as leads, not as a backlog.
