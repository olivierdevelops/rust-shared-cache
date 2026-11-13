---
document_id: REL-0.3.6
title: Release Notes — rust-shared-cache v0.3.6
document_type: release
status: released
created_date: 2026-11-13
last_updated: 2026-11-13
document_revision: 2
authors:
  - Oliver Luo
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cache
  - gc
  - doctor
affected_versions:
  from: "0.3.5"
  to: "0.3.6"
version: "0.3.6"
git_tag: "none — shipped within tag v0.3.7"
commit_sha: "pending — working tree is uncommitted"
release_date: pending
source_branch: master
previous_version: "0.3.5 (no tag; see REL-0.3.5)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0004 / PLAN-2026-0008 Phase 2 (N7): the store threshold defaults to 0 ms and is tunable with RUST_CACHE_MIN_COMPILE_MS; doctor reports the effective policy.
reason: A fixed 250 ms threshold kept fast-compiling crates out of the cache, which cost hits and disk sharing and could not be changed.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 1
      roadmap_item_id: RM-001
      relationship: advances
      contribution: Fast crates are shared; union disk stays within +1.4% of stock in every measured cell.
      local_ids: [U-01]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 1
      scenario_ids: [SC-06]
      relationship: implements
      local_ids: [U-01, U-02]
      contribution: Threshold default and override.
    - document_id: USECASE-2026-0003
      document_revision: 1
      scenario_ids: [SC-01, SC-02]
      relationship: implements
      local_ids: [U-03]
      contribution: Doctor policy line and warning.
related_documents:
  - PROP-2026-0004
  - PLAN-2026-0008
  - TEST-2026-0002
  - RPT-2026-0012
  - INC-2026-0003
  - DEMO-2026-0004
  - REL-0.3.5
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-13
---

# Release Notes — v0.3.6

> **Status:** Released within tag `v0.3.7` — no separate tag (no build was shipped at this version)
> **Previous:** [REL-0.3.5](rel-0.3.5-release-notes.md) · **Plan:** PLAN-2026-0008
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.6 (`Cargo.toml`, `Cargo.lock` updated) |
| Git tag | none — shipped within `v0.3.7` |
| Commit | the `v0.3.7` release commit (see REL-0.3.7) |
| Owner approval of PROP-2026-0004 | **approved at r5, 2026-11-13** |

## Plan

PLAN-2026-0008 Phase 2.

## Project Goals and Roadmap Alignment

GOAL-001 advances; GOAL-002 constrains (front matter).

## Use-Case Alignment

USECASE-2026-0001 SC-06; USECASE-2026-0003 SC-01, SC-02.

## Project Standards Baseline

`docs/standards/index.md` rev 1. GATE-003 (`vhco validate/sync`) **not run**.

## User Requirements

PROP-2026-0004 R5, R6, R11 (partly).

## Added

| ID | Update |
|---|---|
| U-01 | **Store threshold default 250 ms → 0 ms.** Every successful cacheable dependency compile is stored |
| U-02 | **`RUST_CACHE_MIN_COMPILE_MS=<n>`** (0–600000). An invalid value is ignored, reported under `RUST_CACHE_VERBOSE=1` and as a `doctor` warning, and never fails a build |
| U-03 | **`doctor`** prints `store policy  min-compile-ms=<n> (default | RUST_CACHE_MIN_COMPILE_MS)` |

## Changed

`CachePolicy::default().minimum_compile_time_ms` 250 → 0. New pure use case `cache.resolve_policy`.
`diagnose_cache` takes the resolved policy.

## Fixed

Nothing beyond REL-0.3.5's probe-race fix, which is in the same tree.

## Removed

The fixed 250 ms threshold (restore with `RUST_CACHE_MIN_COMPILE_MS=250`).

## Released Updates and Verification

| Update | Verified by |
|---|---|
| U-01 | TEST-2026-0002 T-07, T-08; RPT-2026-0012 |
| U-02 | TEST-2026-0002 T-07 (valid and ten invalid forms), T-08; DEMO-2026-0004 §4 |
| U-03 | TEST-2026-0002 T-14 |

## Tests

TEST-2026-0002: **PARTIAL** — all runnable tests pass (suite: 181 passed); `vhco` gates not run.

## Validation

Implemented from the PROP-2026-0004 inventory: API-01, API-06 (policy parameter; remap parameter is
Phase 3), TYPE-03, TYPE-04, TYPE-07 (policy field), IO-01, IO-04. **Not yet implemented:** API-07–API-09,
TYPE-08, IO-02, IO-07–IO-10, the `auto-remap` and `debugger` doctor lines. `vhco`-based comparison not possible.

## Measured Results

RPT-2026-0012. Miss overhead **+1.5%** (gate ≤ +5%). Union disk within **+1.4%** of stock in all 16
cells (default configuration), and **−65% / −76%** at 100% overlap (N=4 / N=8, remapped). Rebuild
speedup **7.62× / 8.11×**. The 250 ms threshold lost 10–26% of hits at ≥ 50% overlap in the sweep.

## Incidents

INC-2026-0003 (see REL-0.3.5).

## Troubleshooting

None new.

## Release Verification Guide and Demo

DEMO-2026-0004 §4.

## Manual

MAN-2026-0001 updated (environment table, "What is cached", Diagnosing).

## System

No change.

## Documentation Impact

README, manual, TEST-2026-0002, RPT-2026-0012, this note, DEMO-2026-0004.

## Source Changes

`src/domain/policy.rs`; `src/features/cache/resolve_policy.rs`; `src/features/doctor/diagnose_cache.rs`;
`src/orchestrator/{setup_wrapper,setup_cli}.rs`; `src/io/cli/report_render.rs`; tests; `vhco-contract.json`.

## Known Issues

- Without `--remap-path-prefix`, nothing is shared across projects (v0.3.7).
- The sweep corpus cannot distinguish 0, 50 and 100 ms; the default is the simplest non-worse value.
- Miss overhead and digest cost were not measured on large crates.

## Limitations

Linux/ext4, one machine, generated corpora of ≤ 44 small crates, N ≤ 8, speed not a same-session A/B
against v0.3.4, `vhco` gates not run, owner approved PROP-2026-0004 r5 on 2026-11-13 (the standards-index confirmation is still open).

## Follow-up Work

PLAN-2026-0008 Phase 3 (automatic remapping).

## Related Documents

PROP-2026-0004 ·
TEST-2026-0002 ·
RPT-2026-0012

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-13 | Oliver Luo | Released within tag `v0.3.7`; no separate tag |
| 1 | 2026-11-13 | Oliver Luo | Draft release note for Phase 2 |
