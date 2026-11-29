---
document_id: REL-0.5.3
title: Release Notes — rust-shared-cache v0.5.3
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
  - gc
affected_versions:
  from: "0.5.2"
  to: "0.5.3"
version: "0.5.3"
git_tag: v0.5.3
commit_sha: 684eb334d2098acd6c7ae1d6aa6e123b8370f8e7
release_date: 2026-11-29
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

> **Status:** Released: annotated tag `v0.5.3` on `684eb33`, on the owner's request ("tag it", 2026-11-29). Not pushed, not published.
> Validation: phase 1 PASS; phase 2 PASS (D-01 found and fixed before release).
> **Previous:** [REL-0.5.2](rel-0.5.2-release-notes.md) · **Plan:** PLAN-2026-0017
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.5.3 |
| Git tag | `v0.5.3` (annotated) |
| Commit | `684eb33` (source identical to `b1877e3`, from which the tested and demo binary was built; later commits are documents only) |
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

306 passed, 0 failed (10 new). Phase 2 found D-01: a cached build script's own binary was not isolated. It was fixed before release, with test T-01b. clippy and fmt clean. `vhco validate` and `vhco sync` green.

## Validation

TEST-2026-0015 phase 1: PASS. Phase 2 pending.

## Measured Results

TEST-2026-0015, no-change build of checkout A after checkout B built:

| Project | v0.5.2: crates / build scripts re-run / then B | v0.5.3 |
|---|---|---|
| bat | 7 / 4 / 3 | 3 / 0 / 0 |
| runcluster | 45 / 5 / 3 | 39 / 0 / 0 |
| xllm | 1 / 1 / 0 | 1 / 0 / 0 |
| fd, mini-redis | 3, 1 / 0 / 0 | unchanged |

Extra disk in the second checkout: bat 117 MB, runcluster 169 MB, xllm 1.8 MB, fd 0. Cost against v0.5.2:
hits +0.43%, cold −0.45%.

## Release Verification Guide and Demo

[DEMO-2026-0009](../demos/demo-2026-0009-build-scripts-stay-put.md): two checkouts built A, B, A, B, A. Going back to A, v0.5.2 re-runs 2 build scripts and B then recompiles 1 unit; v0.5.3 re-runs none and B compiles nothing.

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
| 2 | 2026-11-29 | Claude | Released: phase 2 figures, demo, tag |
| 1 | 2026-11-29 | Claude | Draft after phase 1 |
