# Contributing

Thank you for helping. This guide says how to build, check and change the code.

## Set up

You need [rustup](https://rustup.rs) and [mise](https://mise.jdx.dev). `rust-toolchain.toml`
pins the toolchain (1.100.0), and rustup installs it the first time you run `cargo`. The
conformance gate also needs a Python 3.12 or newer virtual environment at `.venv`; the setup
is in the `xgi-conformance` job of `.github/workflows/ci.yml`.

## The checks

Run these before you open a pull request. CI runs the same mise tasks.

| Command | What it checks |
| --- | --- |
| `mise run rust:check` | format, clippy with warnings denied, tests and docs for the workspace except the Bevy and topology crates; then clippy, tests and docs for the core crate with every feature on; then `mise run rust:features` |
| `mise run rust:features` | the core crate builds with no feature, and with each feature alone, without the defaults |
| `mise run rust:msrv` | the build at the minimum Rust version: the workspace except the Bevy and topology crates, then the core crate with every feature on |
| `mise run rust:bevy` | the Bevy crate: its lib with its own features, clippy, tests, docs, then its own floor |
| `mise run rust:topology` | the topology crate (Bevy and Rapier): clippy and tests with and without `deterministic`, docs, then its own floor |
| `mise run py:gate` | the XGI conformance gate (needs `.venv` and a built extension: `.venv/bin/maturin develop`) |
| `cargo deny check` | advisories, licenses and sources |
| `cargo package -p hypergraph-rs --locked` | the core crate packs. Nothing is published |
| `cargo +nightly update -Z direct-minimal-versions`, then `cargo test -p hypergraph-rs --all-features` | every direct dependency at the lowest version `Cargo.toml` allows still works; `git checkout Cargo.lock` afterwards |
| `cargo semver-checks -p hypergraph-rs` | the version in `Cargo.toml` is large enough for the API change since the newest version on crates.io ([cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks)) |

Run one cargo command at a time: they share one build directory and lock it.

## The minimum Rust version

`rust-version` in `Cargo.toml` is 1.90. It holds for the workspace and for every feature of
the core crate, and `mise run rust:msrv` checks it. It is the lowest version the newest
dependencies allow. Dependencies are kept at their newest versions here, so the floor follows
them: when a newer dependency needs a newer Rust, raise `rust-version` in the same change. Do
not hold a dependency back to keep the floor.

The Bevy crate, `crates/hypergraph-rs-bevy`, has its own floor: `rust-version` in its own
`Cargo.toml`, 1.97.1, which is Bevy's. `mise run rust:check` and `mise run rust:msrv` leave
it out, and `mise run rust:bevy` checks it at that floor. The topology crate,
`crates/hypergraph-rs-topology`, has the same floor and is left out the same way;
`mise run rust:topology` checks it.

## Tests

- Tests of the core crate are files directly under `crates/hypergraph-rs/tests/`, one file for
  each area (`test_member_data.rs`, `test_id_lookup.rs`, ...). Doc examples run as tests too.
- `crates/hypergraph-rs/tests/conformance/main.rs` replays XGI's recorded answers from
  `crates/hypergraph-rs/conformance/xgi_ground_truth.json`. Do not edit that file by hand.
  `mise run rust:fixtures` regenerates it from XGI 1.1. A change in it is news: find out why
  before you commit it.
- Write the test first and see it fail for the reason you expect.
- Nothing may depend on the order in which a `HashMap` is iterated. Listings follow insertion
  order.

## The XGI conformance gate

The Python package in `python/hypergraph_rs` must behave like XGI. `mise run py:gate` builds
no extension itself. It runs, against the extension in `.venv`:

1. the symbol audit, which fails when `tests/DEFERRED_SYMBOLS.md` is out of date
   (`mise run py:symbols` rewrites it);
2. the checks on the registers in `compat/` (`exclusions.toml`, `divergences.toml`,
   `partial_symbols.toml`) and on the manifest;
3. the ported XGI test suite in `tests/ported`.

A ported test that fails is put in one of the classes in `tests/EXCLUSIONS.md`: fix the
binding, fix the core, or record a reason in `compat/exclusions.toml`. Never record one to
hide a bug that can be fixed.

XGI is pinned at exactly 1.1 on purpose, and the gate refuses any other version. The tests in
`tests/ported` are copies of XGI's own, written only by `mise run py:import-tests <tag>`, and
they carry XGI's license in `tests/ported/LICENSE-XGI.md`. Do not edit them by hand.

Three parts of XGI 1.1 are left to later plans, each with its own owner in
`compat/exclusions.toml` (`tests/EXCLUSIONS.md` names their entries): the online data loaders,
user-defined statistics, and XGI's documentation examples run as tests. Drawing with matplotlib
and `xgi.skill` are out of scope.

## Following a new XGI release

Every XGI release is followed by a new conformance pass, as the raise to 1.1 did
(`plans/2026-11-21-xgi-1-1-raise.md`):

1. Add the tag and its commit to `KNOWN_TAGS` in `tools/import_tests.py`.
2. Run `mise run py:import-tests <tag>`, move the pin (`XGI_TARGET`, CI, the mise tasks) and
   install the new XGI in `.venv`.
3. Run the ported suite and file every new failure in `compat/exclusions.toml` as a strict
   expected failure, with the task that clears it as its owner (widen `OWNER_PATTERN` in
   `tools/taxonomy.py` for the pass, and narrow it again when the pass closes).
4. Regenerate the Rust oracle with `mise run rust:fixtures` and re-measure
   `compat/divergences.toml`, with the evidence in `docs/superpowers/specs/evidence/`.
5. Clear the owned entries one task at a time, and close with the release notes.

## Updating dependencies

Everything is kept at its newest version: the crates, the toolchain pinned in
`rust-toolchain.toml`, and the actions in `.github/workflows/`. Security fixes arrive as
ordinary releases, and a crate that is held back misses them.

Run `cargo update`. For a new major version, change the requirement in `Cargo.toml` first.
Then run every check above. The workspace uses resolver 2 on purpose: an update takes the
newest version of every crate, and if one needs a newer Rust than `rust-version`, the floor
check fails. Raise the floor then. A newer toolchain brings new lints; fix what they find.

A requirement's floor in `Cargo.toml` is a promise to users that any version it allows works.
When code starts to use something a newer version of a crate added, raise the floor; the
`minimal-versions` job in CI fails until you do.

Dependabot opens a pull request each week for the crates and for the actions. Every Monday,
with nothing changed here, CI also runs:

- the full CI (`ci.yml`), because the Python test tools are unpinned;
- `cargo deny check` (`supply-chain.yml`), because a new advisory lands on its own;
- CodeQL (`codeql.yml`);
- `drift.yml`: the core crate's tests and docs with every dependency at its newest version
  (`cargo update`, which is what a new user of the crate gets, since a library's lockfile is
  not published) on the newest stable Rust and on beta. A failure there is a dependency or a
  Rust release about to break users: fix it before Dependabot's pull request or the next Rust
  release lands.

Do not add a direct dependency on `petgraph`: it comes through `rustworkx-core`, and a second
copy would be a different, incompatible type.

## The license text in the package

`crates/hypergraph-rs/LICENSE` is a copy of the `LICENSE` at the root, so that the packed
crate carries the license text. If you change one, change the other.
`crates/hypergraph-rs/LICENSE-XGI.md` carries XGI's license, because the crate is a port of
XGI. When the XGI pin moves, update the tag and commit it names.

## Releasing to crates.io

Only the core crate, `hypergraph-rs`, is published. Every other crate has `publish = false`.
Contributors and agents never run `cargo publish` and never hold a token: a release is a
commit merged to `main`, and `.github/workflows/release.yml` publishes it with a short-lived
token from crates.io trusted publishing.

The version follows Semantic Versioning on its own, not XGI's numbers; the README's
"Versions and XGI" section has the policy and the table.

### Between releases

The version in the root `Cargo.toml` is the next release's, and its section in `CHANGELOG.md`
is headed `## [X.Y.Z] - unreleased` and opens with `Mirrors XGI A.B.`, the `xgi_version` of
`compat/upstream_tests.toml`. Two checks keep the version large enough on every pull request:

- `cargo-semver-checks` (`ci.yml`) compares the public Rust API with the newest version on
  crates.io;
- `tools/commits.py check-version` (`commits.yml`) reads the Conventional Commits since the
  last release tag. It catches what an API comparison cannot: a change of behaviour, or a
  break in the Python package, marked with `!`.

A pull request that needs a larger version raises it in the same change: `version` in the root
`Cargo.toml` and in the python crate's requirement on the core crate, `cargo update
--workspace`, and the section heading. Cargo reads `0.x.y` as `x` being the major version, so
while the crate is 0.x a break raises the minor version and a feature or a fix the patch.

Every changelog entry is written by hand, for users, in the pull request that makes the
change, and every entry that adds or removes a difference from XGI names its id in
`compat/divergences.toml`. The changelog is not generated from commit messages: a commit
subject cannot carry the XGI divergences a user of a scientific library needs to read.

### Making a release

1. On a branch from `main`, run `python3 -m tools.release prepare` (or `prepare X.Y.Z` for a
   larger version than the one in `Cargo.toml`). It refuses a version smaller than the commits
   since the last release need, dates the changelog section, adds the README table row, and
   sets the version and `Cargo.lock`.
2. Commit it as `chore(release): hypergraph-rs X.Y.Z (XGI A.B)`, open a pull request, and
   merge it with every check green. Only the owner merges a release pull request.
3. On the push to `main`, `release.yml` sees a dated section for a version crates.io does not
   have. It makes the annotated tag `vX.Y.Z` with the message `hypergraph-rs X.Y.Z (XGI A.B)`,
   checks it with `tools/check_release.py`, runs the core crate's tests, cargo-semver-checks
   and the dry run, and publishes. Then it pushes the tag and makes the GitHub release, whose
   notes are the changelog section and the attribution to XGI.

The publish job runs in the `crates-io` environment. With the owner as its required reviewer
(repository Settings, Environments), every publish waits for one click. An undated section
never publishes, so ordinary merges do nothing. If a run fails after the publish, re-run the
failed job: the tag and release steps skip what already exists.

The crates.io trusted publisher names the repository `percy-raskova/hypergraph-rs`, the
workflow `release.yml` and the environment `crates-io`. Renaming either stops publishing.

A published version cannot be deleted, only yanked. Do not publish with a known wrong result
in it.

## Commit messages

Pull request titles and every commit on a pull request into `main` follow
[Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/), and
`commits.yml` checks them with `tools/commits.py lint`:

```text
type(scope)!: what changed

The body, when there is one: what changed and why, in plain sentences.

BREAKING CHANGE: what breaks, for whom.
```

The types are `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`,
`revert` and `style`. The scope is optional and lower case: the area, such as `core`, `stats`,
`io`, `deps`, `compat` or `topology`. The summary is in the present tense, with no full stop,
and the whole first line is at most 100 characters, with a blank line after it. Mark a change
that breaks code written against the last release with `!` after the type or scope, or with a
`BREAKING CHANGE:` footer; that includes a change of a numerical result or a break in the
Python package. `feat` asks for a new feature version, `fix` and `perf` for a patch, and the
other types for none. Squash `fixup!` commits before merging. Make one commit for each unit of
work, and make sure the checks pass for it. `python3 tools/commits.py required` prints the
smallest next version the commits since the last release allow.

## Reporting a security problem

Do not open a public issue. See `SECURITY.md`.
