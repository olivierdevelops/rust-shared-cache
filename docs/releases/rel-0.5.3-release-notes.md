---
document_id: REL-0.5.3
title: Release Notes — rust-shared-cache v0.5.3
document_type: release
status: draft
created_date: 2026-11-29
last_updated: 2026-11-29
document_revision: 1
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
  - gc
affected_versions:
  from: "0.5.2"
  to: "0.5.3"
version: "0.5.3"
git_tag: null
commit_sha: null
release_date: null
source_branch: master
previous_version: "0.5.2 (tag v0.5.2)"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0014 / PLAN-2026-0017 — own copies for build-script inputs that need a newer time.
reason: After v0.5.2, going back to a checkout still re-ran build scripts whose dependencies have build scripts (TEST-2026-0014 T-05, bat).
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
      contribution: Completes the repair of link materialization for multi-checkout use.
      local_ids: [U-01]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 6
      scenario_ids: [SC-18]
      relationship: delivers
      local_ids: [U-01]
      contribution: SC-18 for projects whose build scripts depend on crates with build scripts.
related_documents: [PROP-2026-0014, PLAN-2026-0017, TEST-2026-0015, INC-2026-0007, REL-0.5.2]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-29
---

# Release Notes — v0.5.3

> **Status:** Draft. Phase 1 PASS; phase 2 (real-project figures, disk, cost, demo) pending. Not tagged.
> **Previous:** [REL-0.5.2](rel-0.5.2-release-notes.md) · **Plan:** PLAN-2026-0017
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.5.3 |
| Git tag | not yet (on the owner's request) |
| Owner approval | PROP-2026-0014 r2, 2026-11-29 |
| Key schema | 7 (unchanged) |

## Upgrade — nothing to do

Keys and the entry format are unchanged. The cache gains `by-digest/` and per-entry `feeds-build-script`
markers, which older versions ignore. The first build of a project after upgrading may still re-run a
build script once.

## Fixed

- **U-01** (INC-2026-0007 remaining risk). After building checkout B, going back to A re-ran build scripts
  whose own dependencies have build scripts, C compiles included, and B then rebuilt a few crates. The
  wrapper now records which cache entries build scripts use. When B's build needs such a file newer, B gets
  its own copy, and the file A shares keeps its time.

## Tests

305 passed, 0 failed (9 new). clippy and fmt clean. `vhco validate` and `vhco sync` green.

## Validation

TEST-2026-0015 phase 1: PASS. Phase 2 pending.

## Measured Results

Pending (TEST-2026-0015 T-05, T-06, T-08). Expected, from PROP-2026-0014's simulation: build-script runs on
going back to A, bat 4 → 0, runcluster 5 → 0, xllm 1 → 0. Disk in a second checkout: bat 136 MB, runcluster
174 MB, xllm 2 MB, fd 0.

## Manual

[MAN-2026-0001](../manuals/man-2026-0001-user-manual.md): "Several checkouts and worktrees (v0.5.2, v0.5.3)"
and an upgrade note. SYS-2026-0001: "Digest index and build-script marks".

## Source Changes

| File | Change |
|---|---|
| `src/domain/manifest.rs`, `src/domain/mod.rs` | `RestorePlan.isolate`, `MarkEdge` |
| `src/features/cache/plan_marks.rs` (new), `plan_restore.rs`, `mod.rs` | the walk below a build script; the isolate flag |
| `src/infra/bundle_store_fs.rs` | digest index, marks, lookup and walk, prune, isolated copy on restore |
| `src/orchestrator/setup_wrapper.rs` | marking on build-script compiles; `is_marked` on hits; index backfill on hits |
| `src/orchestrator/setup_cli.rs` | `gc` prunes the index |
| `vhco-contract.json` | field, type, input, use case, surface call, flows |
| `tests/…` | T-01..T-04, T-07, T-09 |

## Known Issues

Crates that are never cached (fd's `tikv-jemalloc-sys`) and a checkout's own crates still rebuild once
after another checkout built. `cargo shared-cache doctor` panics on a closed pipe (`| head`); harmless.

## Related Documents

PROP-2026-0014, PLAN-2026-0017,
TEST-2026-0015.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-11-29 | Claude | Draft after phase 1 |
