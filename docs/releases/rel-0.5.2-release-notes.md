---
document_id: REL-0.5.2
title: Release Notes — rust-shared-cache v0.5.2
document_type: release
status: released
created_date: 2026-11-29
last_updated: 2026-11-29
document_revision: 2
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cache
  - materialize
affected_versions:
  from: "0.5.1"
  to: "0.5.2"
version: "0.5.2"
git_tag: v0.5.2
commit_sha: e7c0e6827943b82400395a5ce6971361762305c6
release_date: 2026-11-29
source_branch: master
previous_version: "0.5.1 (tag v0.5.1)"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0013 / PLAN-2026-0016 — a hit raises a shared file's mtime only to the newest input, never to now (INC-2026-0007).
reason: A build in one checkout made the next build in every other checkout recompile dependencies.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 17
      roadmap_item_id: RM-001
      relationship: maintains
      contribution: Restores the delivered link materialization for multi-checkout use.
      local_ids: [U-01]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 6
      scenario_ids: [SC-18]
      relationship: delivers
      local_ids: [U-01]
      contribution: Returning to a checkout rebuilds only its own crates.
related_documents: [PROP-2026-0013, PLAN-2026-0016, TEST-2026-0014, INC-2026-0007, TEST-2026-0012, REL-0.5.1]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-29
---

# Release Notes — v0.5.2

> **Status:** Released: annotated tag `v0.5.2` on `e7c0e68`, on the owner's request ("tag it", 2026-11-29). Not pushed, not published. Installed after TEST-2026-0012 finishes measuring with v0.5.1.
> Validation: phase 1 PASS; phase 2 T-05 PARTIAL (bat), T-08 PASS.
> **Previous:** [REL-0.5.1](rel-0.5.1-release-notes.md) · **Plan:** PLAN-2026-0016
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.5.2 |
| Git tag | `v0.5.2` (annotated) |
| Commit | `e7c0e68` (source identical to `689789e`, from which the demo binary was built; later commits are documents only) |
| Owner approval | PROP-2026-0013 r1 and USECASE-2026-0001 r6 (SC-18), 2026-11-29 |
| Key schema | 7 (unchanged) |

## Upgrade — nothing to do

Keys and the entry format are unchanged, so the cache stays warm.

## Plan

PLAN-2026-0016, one phase of code plus a measurement phase.

## Project Goals and Roadmap Alignment

GOAL-002 via RM-001 (delivered link materialization, maintained). No new roadmap item.

## Use-Case Alignment

USECASE-2026-0001 r6 SC-18 (return to a checkout), approved 2026-11-29.

## Project Standards Baseline

GATE-001..005; vhco 1.7.1 `validate` and `sync` green.

## User Requirements

The owner: "approved PROP-2026-0013, implement it as v0.5.2" (2026-11-29).

## Added

Nothing user-visible.

## Changed

Nothing user-visible beyond the fix.

## Fixed

- **U-01** (INC-2026-0007, since v0.3.0).
  A hit set each restored file's mtime to "now". The file is hard-linked into every target directory
  holding the entry, so each other checkout's next build recompiled the dependencies that use it, and
  the first checkout then rebuilt again. A restored file is now raised to the newest of the inputs Cargo
  compares it against (its `--extern` files and its build-script run), only if it is older.

## Removed

Nothing.

## Released Updates and Verification

| Update | Verification |
|---|---|
| U-01 | TEST-2026-0014 T-01 (fails on v0.5.1 with 10 units; passes), T-02..T-04, T-06, T-07 |

## Tests

296 passed, 0 failed (7 new). clippy and fmt clean. `vhco validate` and `vhco sync` green.

## Validation

TEST-2026-0014 phase 1: PASS. Phase 2 pending.

## Measured Results

TEST-2026-0014 T-05, no-change rebuild of checkout A after checkout B built (two rounds):

| Project | v0.5.1 | v0.5.2 |
|---|---|---|
| fd | 24 units, 36.8 / 28.3 s | 3 units, 0.56 / 0.57 s |
| xllm | 129 units, 5.9 / 11.3 s | 1 unit, 3.5 / 6.7 s |
| mini-redis | 25 units, 0.77 / 1.57 s | 1 unit, 0.58 / 1.28 s |
| bat | 84 units, 3.37 / 6.09 s | 7 units, 3.31 / 4.94 s (three C build scripts still re-run) |

No rebuild loop on any project. T-08: hit −0.42%, cold +0.42% against v0.5.1 (≤ +1% required).

## Incidents

INC-2026-0007, fixed by this release.

## Troubleshooting

If a checkout keeps recompiling on every build, run it with `cargo build -v` and report the `Dirty`
lines Cargo prints.

## Release Verification Guide and Demo

[DEMO-2026-0008](../demos/demo-2026-0008-returning-to-a-checkout.md): two checkouts built A, B, A, B, A. v0.5.1: back to A compiles 10 units, B then 1. v0.5.2: 1, then 0.

## Manual

[MAN-2026-0001](../manuals/man-2026-0001-user-manual.md): new section "Several checkouts and worktrees
(v0.5.2)", an upgrade note, and a note that Cargo replays `RUST_CACHE_VERBOSE` lines for fresh units.

## System

No change to the file layout.

## Documentation Impact

Manual, README "Limits", CHANGELOG, PROP-2026-0013 (approved), USECASE-2026-0001 r6 (approved),
INC-2026-0007 (resolution), PLAN-2026-0016, TEST-2026-0014, this document.

## Source Changes

| File | Change |
|---|---|
| `src/domain/manifest.rs` | `RestorePlan.not_before_ns` |
| `src/features/cache/plan_restore.rs` | `input_mtimes_ns` parameter; todo `raise-not-reset` |
| `src/infra/bundle_store_fs.rs` | `touch` (now) replaced by `raise_mtime` (to the bound, only if older) |
| `src/infra/input_times.rs` | new: `input_mtimes_ns` |
| `src/orchestrator/setup_wrapper.rs` | hit path gathers input times at the edge |
| `vhco-contract.json` | field, parameter, todo, flow input, infra entry |
| `tests/e2e_cache.rs`, `tests/cache_store_restore.rs` | T-01..T-04, T-06 |

## Known Issues

With hard links, returning to a checkout after building another still recompiles that checkout's own
crates that depend on raised files, once. A build script whose dependencies have build scripts (bat:
`cc` → `jobserver` → `libc`) re-runs once, with its C, and the other checkout then rebuilds the few
crates that depend on it (TEST-2026-0014 T-05). `RUST_CACHE_MATERIALIZE=copy` avoids it at the cost of disk
sharing.

## Limitations

Measured on ext4 with Cargo 1.96. Other Cargo versions are covered by CI on 1.85, 1.96.0 and stable.

## Follow-up Work

Reflink-first materialization on btrfs/XFS (PROP-2026-0013 A1), as its own proposal, if the owner wants it.

## Related Documents

PROP-2026-0013, PLAN-2026-0016,
TEST-2026-0014, INC-2026-0007.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-29 | Claude | Released: phase 2 figures, demo, tag |
| 1 | 2026-11-29 | Claude | Draft after phase 1 |
