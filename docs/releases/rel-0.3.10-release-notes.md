---
document_id: REL-0.3.10
title: Release Notes — rust-shared-cache v0.3.10
document_type: release
status: released
created_date: 2026-11-14
last_updated: 2026-11-14
document_revision: 2
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - explain
  - wrapper
  - cli
affected_versions:
  from: "0.3.9"
  to: "0.3.10"
version: "0.3.10"
git_tag: v0.3.10
commit_sha: 6dad6361b5e09a911954897a7efbae572543f25c
release_date: 2026-11-14
source_branch: master
previous_version: "0.3.9 (tag v0.3.9)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0006 r6 Phase 1 / PLAN-2026-0010 — explanation and consumer records, `cargo shared-cache why` and `align` with root-cause tracing and per-version units.
reason: Users could not see why a crate was stored twice; on xllm one feature on one crate (bitflags +std) caused 306.8 MiB of duplicates that no tool showed.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 8
      roadmap_item_id: RM-003
      relationship: advances
      contribution: Shows why entries are not shared, down to the root cause.
      local_ids: [U-01, U-02, U-03]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0003
      document_revision: 2
      scenario_ids: [SC-03, SC-04, SC-05]
      relationship: implements
      local_ids: [U-01, U-02, U-03]
      contribution: why, align and the unexplained/unknown/invalid paths.
related_documents:
  - PROP-2026-0006
  - PLAN-2026-0010
  - TEST-2026-0006
  - RPT-2026-0017
  - REL-0.3.9
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-14
---

# Release Notes — v0.3.10

> **Status:** Released — annotated tag `v0.3.10` on `6dad636`
> **Previous:** [REL-0.3.9](rel-0.3.9-release-notes.md) · **Plan:** PLAN-2026-0010
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.10 (`Cargo.toml`, `Cargo.lock`) |
| Git tag | `v0.3.10` (annotated: "Explain sharing: why/align with root-cause tracing per package version") |
| Commit | `6dad636` |
| Owner approval | PROP-2026-0006 r4 and r6, ROADMAP r8 (RM-003), USECASE-2026-0003 r2 — 2026-11-14 |
| Key schema | 7 (unchanged) |

## Upgrade

Nothing to do. Entries stored before v0.3.10 have no explanation record and are listed as
*unexplained*; they gain one when stored again.

## Plan

PLAN-2026-0010 Phase 1. Phases 2–3 (scan/sweep/dedupe) are deferred.

## Project Goals and Roadmap Alignment

GOAL-001 through RM-003 (front matter).

## Use-Case Alignment

USECASE-2026-0003 r2 SC-03 (U-01), SC-04 (U-02), SC-05 (U-03).

## Project Standards Baseline

`docs/standards/index.md` r1; `vhco` gates not run (TEST-2026-0006).

## User Requirements

PROP-2026-0006 UQ-01, UQ-02, UQ-04.

## Added

- **U-01 `cargo shared-cache why <crate>`**: every variant of the crate per package version, the
  most-used one first, and for each other variant the exact fields that differ.
- **U-02 `cargo shared-cache align`**: crates stored in several variants ranked by bytes. Variants that
  differ only in their dependencies are traced to the dependency behind them, and the **root causes**
  are listed first.
- **U-03** explanation (`explain.json`) and consumer (`consumers/<t>.json`) records beside each new
  cache entry. Environment values are stored only as digests.

## Changed

Nothing in existing commands or the key.

## Fixed

Nothing.

## Removed

Nothing.

## Released Updates and Verification

| ID | Update | Verification |
|---|---|---|
| U-01 | `why` | T-01..T-04, T-07, T-08, T-30 |
| U-02 | `align` with root tracing | T-05, T-06, T-08, T-27..T-30 |
| U-03 | records | T-07, T-25 |

## Tests

266 passing (TEST-2026-0006).

## Validation

Substitute contract sync clean; `vhco` not run.

## Measured Results

| Measure | Result |
|---|---|
| xllm pair, `align` | root `bitflags@2.13.0` **features (+std)**: 13 dependents, **306.8 MiB** |
| All-hit rebuild vs v0.3.9 | −0.1% (n=30) |

## Incidents

None.

## Troubleshooting

An `[u] unexplained` group means entries stored by an earlier version; rebuild to record them.

## Release Verification Guide and Demo

`cargo shared-cache align` after building two checkouts of one project; RPT-2026-0017 shows the xllm run.

## Manual

MAN-2026-0001 *Explaining sharing — `why` and `align`*.

## System

SYS-2026-0001 *Explanation and consumer records*.

## Documentation Impact

README, manual, file layout, USECASE-2026-0003 (r2 delivered), TEST-2026-0006, RPT-2026-0017.

## Source Changes

New: `src/domain/explain.rs`, `src/features/explain/{mod,ports,compare_variants,plan_alignment}.rs`,
`src/infra/explain_store_fs.rs`, `tests/explain.rs`. Changed: `setup_wrapper.rs` (record and consumer
writes), `setup_cli.rs`, `io/cli/{mod,report_render}.rs`, `entry_store.rs` (shared byte accounting).

## Known Issues

- Closure records (since v0.3.4) store the plaintext values of variables a dependency reads with
  `env!` (PLAN-2026-0010 F-2). The new records store digests only.

## Limitations

`align` is advice only. It cannot see why a feature is enabled, only that it is.

## Follow-up Work

Owner decision on F-2. Deferred: scan/sweep/dedupe.

## Related Documents

PROP-2026-0006 ·
TEST-2026-0006 ·
RPT-2026-0017

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-14 | Oliver Luo | Released: tag `v0.3.10` on `6dad636` (owner: "Approve r6, finish v0.3.10") |
| 1 | 2026-11-14 | Claude | Draft release note |
