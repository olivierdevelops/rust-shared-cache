---
document_id: REL-0.5.0
title: Release Notes — rust-shared-cache v0.5.0
document_type: release
status: released
created_date: 2026-11-28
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
  - wrapper
  - infra (target-dir locator, explain store)
  - explain
  - cli (stats)
affected_versions:
  from: "0.4.0"
  to: "0.5.0"
version: "0.5.0"
git_tag: v0.5.0
commit_sha: 296baaf18cac2fc7ac4e53de4a3675c716e8766f
release_date: 2026-11-28
source_branch: master
previous_version: "0.4.0 (tag v0.4.0)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0010 / PLAN-2026-0014 — pre-existing target directories share again (INC-2026-0006); verbose reason when remapping is impossible; cost.json per entry; Cache reuse section in stats.
reason: Since v0.3.7 a target directory that existed before Cargo ran got no automatic remap and shared nothing, silently. And no command showed what the cache had saved.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 16
      roadmap_item_id: RM-008
      relationship: maintains
      contribution: Pre-existing target directories share again.
      local_ids: [U-01, U-02]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 16
      roadmap_item_id: RM-008
      relationship: advances
      contribution: stats reports what the cache served.
      local_ids: [U-03]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 5
      scenario_ids: [SC-17, SC-04]
      relationship: implements
      local_ids: [U-01, U-02]
      contribution: pre-existing target directory; reason line.
    - document_id: USECASE-2026-0003
      document_revision: 5
      scenario_ids: [SC-08]
      relationship: implements
      local_ids: [U-03]
      contribution: Cache reuse section.
related_documents: [PROP-2026-0010, PLAN-2026-0014, INC-2026-0006, TEST-2026-0010, RPT-2026-0020, REL-0.4.0]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-28
---

# Release Notes — v0.5.0

> **Status:** Released — annotated tag `v0.5.0` on `296baaf`; not pushed, not published
> **Previous:** [REL-0.4.0](rel-0.4.0-release-notes.md) · **Plan:** PLAN-2026-0014
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.5.0 (`Cargo.toml`, `Cargo.lock`) |
| Git tag | `v0.5.0` (annotated: "Pre-existing target directories share again; stats reports what the cache saved") |
| Commit | `296baaf` |
| Owner approval | PROP-2026-0010 r1, ROADMAP r16 (RM-008), USECASE-2026-0001 r5, USECASE-2026-0003 r5 — 2026-11-28 |
| Key schema | 7 (unchanged; the cache stays warm) |

## Upgrade — nothing to do

Projects whose target directory existed before Cargo ran start sharing. The entries they stored under
per-project keys age out through automatic gc. `stats` reports compile time only for entries stored from
this version on, and says how many those are.

## Plan

PLAN-2026-0014, two phases, baseline tag `v0.4.0`.

## Project Goals and Roadmap Alignment

GOALS-2026-0001 GOAL-001 (maintains) and GOAL-002 (advances) through ROADMAP-2026-0001 r16 / RM-008.

## Use-Case Alignment

USECASE-2026-0001 r5 SC-17 (new) and SC-04 (reason line); USECASE-2026-0003 r5 SC-08 (new).

## Project Standards Baseline

`docs/standards/index.md` r1. Real `vhco validate` / `vhco sync` gates run (vhco 1.1.0), see Validation.

## User Requirements

PROP-2026-0010 UQ-01..UQ-03 (owner, 2026-11-28).

## Added

- **U-02** `RUST_CACHE_VERBOSE=1` prints `rust-cache-rustc: remap unavailable <crate> (no Cargo target directory found above --out-dir)`
  when no target directory is found, so a project that shares nothing says why.
- **U-03** `cargo shared-cache stats` starts with a **Cache reuse** section read from the cache itself:
  entries, entries used by at least two target directories, restores elsewhere, bytes restored instead of
  compiled, compile time avoided. Each figure is a lower bound.
- `<entry>/cost.json` (`{"compile_ms": …}`) is written for each stored entry.

## Changed

- The `Machine-wide` section of `stats` is unchanged but now follows the new section.

## Fixed

- **U-01** INC-2026-0006: a target
  directory that existed before Cargo's first build in it (`mkdir target`, a restored CI cache, a volume, a
  pre-made `CARGO_TARGET_DIR`) had no `CACHEDIR.TAG`, so no automatic remap was added and every dependency
  missed. The locator now also accepts Cargo's `.rustc_info.json`. `doctor` reports `auto-remap on` in such
  a project. Present since v0.3.7.

## Removed

Nothing.

## Released Updates and Verification

| Update | Verified by |
|---|---|
| U-01 | T-01 (failed on v0.4.0 first), T-03, T-08 (xllm, pre-made dir: v0.4.0 0/270 hits, v0.5.0 270/270), CMD-03 check |
| U-02 | T-02 |
| U-03 | T-04, T-05, T-06 |

## Tests

TEST-2026-0010.

## Validation

fmt and clippy clean; `cargo test --release` 289 passed, 0 failed; `vhco validate .` no violations; `vhco sync .` 41 items, the v0.4.0 baseline, none from this release (TEST-2026-0010 T-09).

## Measured Results

RPT-2026-0020: cost against v0.4.0 all-hit +0.60% (n=30), cold −0.57% (n=20); xllm in a `mkdir`-made target directory 0/270 → 270/270 hits.

## Incidents

INC-2026-0006 resolved by this release.

## Troubleshooting

None new.

## Release Verification Guide and Demo

[DEMO-2026-0007](../demos/demo-2026-0007-pre-existing-target-dirs-and-stats.md) shows each v0.5.0 feature with real output, with a v0.4.0 contrast run (added 2026-11-28, run against v0.5.1). Quick check:

```bash
mkdir -p /tmp/premade && CARGO_TARGET_DIR=/tmp/premade RUST_CACHE_VERBOSE=1 cargo build   # hits, not misses
cargo shared-cache stats
```

## Manual

MAN-2026-0001: remapping (second marker, reason line, the `--target` caveat), `stats` rewritten, upgrade note.

## System

SYS-2026-0001: compile-time records; target-directory markers.

## Documentation Impact

README `stats` row, CHANGELOG, manual, file layout, USECASE-2026-0001/-0003 r5, ROADMAP r16.

## Source Changes

- `src/infra/target_dir_locator.rs`: second marker.
- `src/orchestrator/setup_wrapper.rs`: reason line; `record_cost` after a store.
- `src/domain/explain.rs`, `src/domain/mod.rs`: `ReuseSummary`, `ExplainedEntry.compile_ms`.
- `src/features/explain/{summarize_reuse,mod,ports}.rs`: use case and port method.
- `src/infra/explain_store_fs.rs`: `cost.json` write and read.
- `src/io/cli/{report_render,mod}.rs`, `src/orchestrator/setup_cli.rs`: the `stats` section.
- `tests/{e2e_cache,remap_plan,explain}.rs`; `vhco-contract.json`.

## Known Issues

- `doctor | head` prints a broken-pipe panic when the pipe closes early (pre-existing).
- `vhco sync` reports 41 drift items that predate this release (PLAN-2026-0014 N-1); none come from it.
- With `--target`, if both `<target>` and `<target>/<triple>` existed before Cargo ran, those builds still
  miss against projects whose triple directory Cargo created (never a wrong artifact).

## Limitations

- Linux only. C code compiled inside build scripts is not cached.
- `stats` counts a target directory once per entry, so rebuilds in the same directory are not counted.

## Follow-up Work

- Owner decision on reconciling the 41 pre-existing `vhco sync` items.
- Publication steps of REL-0.4.0 (repository, push, CI, `cargo publish`).

## Related Documents

PROP-2026-0010 ·
PLAN-2026-0014 ·
INC-2026-0006

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 3 | 2026-11-28 | Claude | Linked DEMO-2026-0007, written after release (AGENTS.md release rule); release content unchanged |
| 2 | 2026-11-28 | Oliver Luo | Released: tag `v0.5.0` on `296baaf` (owner: "approved, tag 0.4.0 then do 0.5.0") |
| 1 | 2026-11-28 | Claude | Draft release note |
