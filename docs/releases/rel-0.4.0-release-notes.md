---
document_id: REL-0.4.0
title: Release Notes — rust-shared-cache v0.4.0
document_type: release
status: released
created_date: 2026-11-14
last_updated: 2026-11-28
document_revision: 3
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cli
  - wrapper
  - gc
  - doctor
  - packaging
  - ci
affected_versions:
  from: "0.3.11"
  to: "0.4.0"
version: "0.4.0"
git_tag: v0.4.0
commit_sha: 4d4084e0f9f0d50582b8f16bde35035f21efcd86
release_date: 2026-11-28
source_branch: master
previous_version: "0.3.11 (tag v0.3.11)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0009 / PLAN-2026-0013 — enable/disable, panic fallback to plain rustc, automatic gc with closure-record deletion, doctor version/wrapper/auto-gc lines, README for new users, CHANGELOG, bug-report template, CI matrix, crates.io packaging.
reason: Before this release only the author could reasonably use the tool. Setup meant hand-editing config, an internal panic failed the build, the cache grew until someone ran gc, and the README was a version history.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 14
      roadmap_item_id: RM-007
      relationship: enables
      contribution: One-command setup; installable and documented.
      local_ids: [U-01, U-04, U-05, U-06]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-003
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 14
      roadmap_item_id: RM-007
      relationship: constrains
      contribution: An internal failure never fails a build.
      local_ids: [U-02]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 14
      roadmap_item_id: RM-007
      relationship: maintains
      contribution: The cache stays bounded with no user action.
      local_ids: [U-03]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0005
      document_revision: 1
      scenario_ids: [SC-01, SC-02, SC-03, SC-04, SC-05, SC-06, SC-07, SC-08]
      relationship: implements
      local_ids: [U-01, U-02, U-05, U-06]
      contribution: enable/disable, fallback, kill switch, install/report/uninstall.
    - document_id: USECASE-2026-0002
      document_revision: 3
      scenario_ids: [SC-06, SC-07]
      relationship: implements
      local_ids: [U-03]
      contribution: Automatic gc and closure-record deletion.
    - document_id: USECASE-2026-0003
      document_revision: 4
      scenario_ids: [SC-07]
      relationship: implements
      local_ids: [U-04]
      contribution: doctor lines.
related_documents:
  - PROP-2026-0009
  - PLAN-2026-0013
  - TEST-2026-0009
  - RPT-2026-0019
  - TEST-2026-0008
  - REL-0.3.11
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-14
---

# Release Notes — v0.4.0

> **Status:** Released — annotated tag `v0.4.0` on `4d4084e`; not pushed, not published
> **Previous:** [REL-0.3.11](rel-0.3.11-release-notes.md) · **Plan:** PLAN-2026-0013
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.4.0 (`Cargo.toml`, `Cargo.lock`) |
| Git tag | `v0.4.0` (annotated: "Ready for other users: one-command enable/disable, panic fallback, automatic gc") |
| Commit | `4d4084e` |
| Owner approval | PROP-2026-0009 r1, ROADMAP r14 (RM-007), USECASE-2026-0005 r1, -0002 r3, -0003 r4 — 2026-11-14 |
| Key schema | 7 (unchanged) |
| Minimum rustc | 1.85 (`rust-version`) |

## Upgrade

Nothing to do. The key is unchanged, so the cache stays warm. If you set `RUSTC_WRAPPER` yourself, that
keeps working; `cargo shared-cache enable` is the alternative. The first automatic gc may delete closure
records unused for more than 90 days, which costs at most one recompile per affected crate.

## Plan

PLAN-2026-0013 Phases 1–4.

## Project Goals and Roadmap Alignment

GOAL-001, GOAL-002, GOAL-003 through RM-007 (front matter).

## Use-Case Alignment

USECASE-2026-0005 r1 SC-01..SC-08; USECASE-2026-0002 r3 SC-06, SC-07; USECASE-2026-0003 r4 SC-07.

## Project Standards Baseline

`docs/standards/index.md` r1. `vhco` gates were not run (TEST-2026-0009).

## User Requirements

PROP-2026-0009 UQ-01..UQ-05.

## Added

- **U-01 `cargo shared-cache enable [--force]` / `disable`.**
  - They set or remove `build.rustc-wrapper` in `$CARGO_HOME/config.toml`.
  - Every other byte is kept, a backup is written, and the file is replaced atomically.
  - Another program's wrapper is never replaced without `--force`.
- **U-02 Panic fallback.**
  - Any panic in the wrapper's own code prints one line,
    `rust-cache-rustc: internal error (…); compiling without the cache`.
  - The crate is then compiled by plain `rustc`.
  - `RUST_CACHE_DISABLE` is documented as the kill switch.
- **U-03 Automatic gc.**
  - After a store, at most once per 24 h, the wrapper starts `cargo-shared-cache gc --auto` in the
    background.
  - `--auto` runs one at a time and writes its report to `<cache>/gc/last-run.log`.
  - Limits come from `RUST_CACHE_MAX_SIZE` and `RUST_CACHE_MAX_AGE_DAYS` (defaults 30GB and 90 days).
    `RUST_CACHE_NO_AUTO_GC=1` turns it off.
  - `gc` now also deletes closure records unused for longer than the age limit, and a hit keeps its
    record fresh.
- **U-04 `doctor`** gains `version`, `wrapper` and `auto gc` lines, plus a `cache DISABLED` line when the
  kill switch is set.
- **U-05 Documentation.**
  - The README is rewritten for new users: who the tool is for, measured results, a 3-step quick start,
    configuration, filesystem notes, limits, troubleshooting and uninstall.
  - `CHANGELOG.md` holds the version history.
  - `.github/ISSUE_TEMPLATE/bug_report.md` asks for `doctor` output.
- **U-06 Packaging and CI.**
  - crates.io metadata, a package of 125 files, full `LICENSE-MIT` and `LICENSE-APACHE` texts, and
    `rust-version = "1.85"`.
  - CI runs on pushes to `master` and `main` and on pull requests, with tests on 1.96.0, stable and 1.85.

## Changed

- `gc --max-size` and `--older-than-days` defaults now come from the environment when set.
- `gc` prints a third line, `closure records: deleted …`, when the age limit is above 0.
- `doctor` prints three new lines first.
- The CLI's `--help` describes the tool instead of "v0.1: artifact observer".

## Fixed

Nothing was broken in v0.3.11 that this release fixes. U-02 closes a robustness gap: a panic used to
fail the build.

## Removed

`tmp545f3eb9/`, a stray test leftover tracked since `3f7bf95`.

## Released Updates and Verification

| ID | Update | Verification (TEST-2026-0009) |
|---|---|---|
| U-01 | enable/disable | T-01..T-06 |
| U-02 | panic fallback, kill switch | T-07 (failed on v0.3.11 first), T-08, T-09 |
| U-03 | automatic gc, closure deletion, env limits | T-10, T-11, T-12, T-14b |
| U-04 | doctor | T-13 |
| U-05 | docs | T-18, T-19 |
| U-06 | packaging, CI | T-15, T-16; T-14 after the first push |

## Tests

283 passing on rustc 1.96.0, and the full suite passing on 1.85 (TEST-2026-0009).

## Validation

Re-run 2026-11-28 on the final tree, before tagging: `cargo fmt --check` clean;
`cargo clippy --all-targets --release -- -D warnings` clean; `cargo test --release` 283 passed, 0 failed;
`vhco validate .` (vhco 1.1.0): no violations. `vhco sync .` could not run: vhco 1.1.0 cannot read
`vhco-contract.json` because `needs.functions` holds bare names where 1.1.0 expects typed `{name, in, out}`
objects. The v0.3.11 contract fails the same way, so this predates v0.4.0. The contract format is migrated
in v0.5.0 (PROP-2026-0010 F-10). Substitute contract sync (TEST-2026-0009) clean.

## Measured Results

- **Cost against v0.3.11 (RPT-2026-0019, T-17).** No measurable change. Medians: all-hit +0.27%
  (n=30), warm hit −0.32% (n=20), cold +0.46% (n=20, with an automatic gc started in every cold round).
- **Real corpus against sccache 0.17.0 (TEST-2026-0008 r2, v0.3.11 binaries).** v0.4.0 changes nothing
  that is cached or served. Ten public projects, six runs. In the two runs at steady machine speed:
  - rust-shared-cache: cold +0.9% to +1.7% against stock, rebuild after `cargo clean` 1.78×, new
    location 1.75–1.76×;
  - sccache: cold +31% to +35%, rebuild 1.94–1.99×, new location 0.70–0.72× (slower than stock).
  - Hit counts were identical in all six runs.

## Incidents

INC-2026-0006, found 2026-11-28, not introduced by this release (present since v0.3.7); open, listed under Known Issues, fixed by PROP-2026-0010 in v0.5.0.

## Troubleshooting

- `enable` says another wrapper is configured: you set sccache or similar. Use `--force` only if you mean
  to replace it.
- `doctor` says `enabled by RUSTC_WRAPPER=…` or warns about an environment override: the shell variable
  wins over the config file. Unset it to use the config.

## Release Verification Guide and Demo

[DEMO-2026-0006](../demos/demo-2026-0006-turning-the-cache-on-and-off.md) walks through every v0.4.0 feature with real output (added 2026-11-28, run against v0.5.1). T-18 in TEST-2026-0009 also runs the README quick start verbatim in an empty `HOME`.

## Manual

MAN-2026-0001 *Turning the cache on and off*, *Bounding the cache*, *Diagnosing*, *Upgrading to v0.4.0*.

## System

SYS-2026-0001 *Automatic gc state*, *Cargo config edited by enable / disable*, closure-record *Last used*.

## Documentation Impact

README, CHANGELOG, manual, file layout, USECASE-2026-0005 r1, -0002 r3, -0003 r4, ROADMAP r14,
TEST-2026-0009, RPT-2026-0019.

## Source Changes

New:
- `src/domain/setup.rs`
- `src/features/setup/{mod,ports,plan_enable,plan_disable}.rs`
- `src/features/gc/due_for_auto_gc.rs`
- `src/infra/{cargo_config_toml,auto_gc_state_fs}.rs`
- `tests/setup.rs`

Changed:
- `setup_wrapper.rs`: panic shell, auto-gc trigger, closure touch.
- `setup_cli.rs`: enable, disable, gc limits and `--auto`, doctor fields.
- `io/cli/{mod,report_render}.rs`.
- `closure_store_fs.rs`: touch and delete.
- `features/closure/ports.rs`, `features/gc/{mod,ports}.rs`, `domain/{closure,gc,mod}.rs`.
- `tests/{e2e_cache,doctor_render}.rs`.
- `Cargo.toml` (`toml_edit`, metadata) and `vhco-contract.json`.

## Known Issues

- `doctor | head` prints a broken-pipe panic when the pipe closes early (pre-existing).
- CI has not run yet: nothing has been pushed.
- INC-2026-0006 (present since v0.3.7): a target directory that existed before Cargo's first build in it (`mkdir target`, a restored CI cache, a volume) gets no automatic remap, so it shares nothing. Workaround: let Cargo create the directory, or `touch <target>/CACHEDIR.TAG`. Fixed by PROP-2026-0010 (v0.5.0).

## Limitations

- Linux only.
- C code compiled inside build scripts is not cached (TEST-2026-0008 F-01).

## Follow-up Work

- C-10, the publication steps (owner's go for each): create the GitHub repository, rename `master` to
  `main`, push, CI green, `cargo publish`, then set `repository`/`homepage`.
- Approved for v0.5.0 (PROP-2026-0010): the savings report in `stats` and the INC-2026-0006 fix. Deferred: prebuilt binaries, macOS, caching build-script C.

## Related Documents

PROP-2026-0009 ·
TEST-2026-0009 ·
TEST-2026-0008

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 3 | 2026-11-28 | Claude | Linked DEMO-2026-0006, written after release (AGENTS.md release rule); release content unchanged |
| 2 | 2026-11-28 | Oliver Luo | Released: tag `v0.4.0` on `4d4084e` (owner: "approved, tag 0.4.0 then do 0.5.0") |
| 1 | 2026-11-14 | Claude | Draft release note |
