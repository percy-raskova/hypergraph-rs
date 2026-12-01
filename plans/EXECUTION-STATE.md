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

- **Agents never publish.** No `cargo publish`, PyPI, npm, twine, `gh release` or
  `wasm-pack publish` from an agent or a session, and no registry tokens. Build, `--dry-run`, pack
  and smoke only. (Cited by `pyproject.toml` and `docs/superpowers/`.)
- **The owner publishes the core crate to crates.io.** On 2026-11-30 the owner decided that
  `hypergraph-rs` (the core crate only) goes to crates.io, and published 0.3.0 by hand. Since
  2026-12-01 a release is a `chore(release)` commit that dates the version's CHANGELOG.md
  section (`python3 -m tools.release prepare`), merged to `main` by the owner;
  `.github/workflows/release.yml` then tags it and publishes it through trusted publishing in
  the `crates-io` environment. Agents may prepare a release pull request but never merge one.
  Every other crate in the workspace keeps `publish = false`. Nothing goes to PyPI or npm;
  that is still the owner's decision.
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
