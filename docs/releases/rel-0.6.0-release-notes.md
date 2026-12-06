---
document_id: REL-0.6.0
title: Release Notes — rust-shared-cache v0.6.0
document_type: release
status: released
created_date: 2026-12-01
last_updated: 2026-12-01
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - trim
  - gc
  - wrapper
  - cli
affected_versions:
  from: "0.5.3"
  to: "0.6.0"
version: "0.6.0"
git_tag: v0.6.0
commit_sha: 74fab76b27f525aa0ed070282de13d477e98731b
release_date: 2026-12-06
source_branch: master
previous_version: "0.5.3 (tag v0.5.3)"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0016 / PLAN-2026-0019 — `cargo shared-cache trim` and automatic trimming of target directories.
reason: Cargo never removes superseded build outputs or test scratch; one project's target/ reached 67 GiB (owner, 2026-12-01).
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 18
      roadmap_item_id: RM-003
      relationship: advances
      contribution: Target directories stop growing with superseded outputs.
      local_ids: [N-01, N-02]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0004
      document_revision: 2
      scenario_ids: [SC-06, SC-07, SC-08, SC-09]
      relationship: delivers
      local_ids: [N-01, N-02]
      contribution: trim by hand and automatically.
related_documents: [PROP-2026-0016, PLAN-2026-0019, TEST-2026-0017, DEMO-2026-0010, REL-0.5.3]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-31
---

# Release Notes — v0.6.0

> **Status:** Released: annotated tag `v0.6.0` on `74fab76`, on the owner's request ("tag both and install with auto trim on", 2026-12-06). Not installed on its own (v0.6.1 was installed); not pushed.
> **Previous:** [REL-0.5.3](rel-0.5.3-release-notes.md) · **Plan:** PLAN-2026-0019
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.6.0 |
| Git tag | `v0.6.0` (annotated) on `74fab76` (includes the INC-2026-0008 fix) |
| Owner approval | PROP-2026-0016 r2, 2026-12-01 |
| Key schema | 7 (unchanged) |

## Upgrade — automatic trim starts

The cache key and entry format are unchanged, so the cache stays warm. From the first build, the wrapper
records the target directory, and the next daily automatic `gc` trims it. Run
`cargo shared-cache trim --dry-run` to see what that will remove; `RUST_CACHE_NO_AUTO_TRIM=1` keeps
everything. Older versions ignore `<cache>/targets/`.

## New

- **N-01 `cargo shared-cache trim [PATH]... [--older-than-days N] [--dry-run] [--json]`.** In each Cargo
  target directory it removes units that a newer unit of the same package and kind replaced and no build
  used for N days (default 2), older incremental directories of a crate, and `target/tmp` entries
  unchanged for N days. The newest unit of every package and kind stays, so the current configuration
  never recompiles. A profile in which Cargo is building is skipped.
- **N-02 Automatic trim.** The wrapper records each target directory it serves (`<cache>/targets/`). The
  daily automatic `gc` trims them all and appends the report to `gc/last-run.log`.
  `RUST_CACHE_NO_AUTO_TRIM`, `RUST_CACHE_TRIM_AFTER_DAYS`, and a `doctor` line `auto trim`.

## Fixed Before Release

- **INC-2026-0008** (found 2026-12-06, before the tag): trim accepted any directory with the standard
  `CACHEDIR.TAG`, which Python venvs also carry, and counted a target directory nested inside another
  twice in its report. A target must now carry Cargo's own marks (`.rustc_info.json` or a profile
  directory with `.fingerprint/`), and nested target directories are trimmed on their own
  (PROP-2026-0018 C-01).

## Tests

321 passed, 0 failed (15 new, including T-03/T-04 of PROP-2026-0018). fmt and clippy clean; `vhco validate` and `vhco sync` green.

## Validation

TEST-2026-0017: T-01..T-13 and T-15 PASS. T-12 (a fresh
build refreshes every unit kind's fingerprint access time) was run first, as the plan required.

## Measured Results

| Measure | Result |
|---|---|
| pyrunctr, `trim --dry-run` (read-only) | would free **30.6 GiB** of 67 GiB: 828 superseded units, 20 incremental dirs, 993 tmp entries; model 32.6 GiB; scan 1.1 s |
| cost vs v0.5.3, interleaved (`ab060.sh`) | all-hit n=30, median 361 → 360 ms, median paired −0.13%; cold n=20, median paired −0.12%; same hits (21/21) |
| cost vs v0.5.3, autobench (`rsc-build-cost`, once in each order, 3 repeats each) | all-hit −1.06%, cold +1.06% (median paired, 90 and 48 pairs), equal CPU time; within this method's ±2–5% run-to-run noise; 69/69 builds with the expected hits per version and run |
| trim end to end, autobench (`rsc-trim`) | 10/10 runs: 3 units and 1 tmp entry removed, dry run = real run, 0 packages compiled afterwards; pyrunctr dry run 3/3, ~0.7 s |

## Release Verification Guide and Demo

[DEMO-2026-0010](../demos/demo-2026-0010-trim.md): two configurations, the first left unused 3 days.
`trim` removes its 3 units and an old test scratch folder (14.8 MiB). The configuration in use then
compiles nothing, and going back recompiles only the project.

## Manual

[MAN-2026-0001](../manuals/man-2026-0001-user-manual.md): "Trimming target directories (v0.6.0)", the
environment table, and an upgrade note. SYS-2026-0001:
"Target-directory registry (v0.6.0)".

## Source Changes

| File | Change |
|---|---|
| `src/domain/trim.rs` (new), `src/domain/mod.rs` | TYPE-01..04 |
| `src/features/trim/` (new): `plan_trim.rs`, `select_trim_targets.rs`, `ports.rs`, `mod.rs` | the rules |
| `src/infra/target_dir_scanner.rs`, `src/infra/target_registry_fs.rs` (new), `src/infra/mod.rs` | walk, locks, removal; the registry |
| `src/io/cli/mod.rs`, `src/io/cli/report_render.rs` | `trim` command, report, doctor line |
| `src/orchestrator/setup_cli.rs` | `trim`, `gc --auto` trims, `doctor` line |
| `src/orchestrator/setup_wrapper.rs` | records the target directory |
| `vhco-contract.json` | feature `trim`, 10 domain types, infra, surface calls, flows |
| `tests/trim_plan.rs`, `tests/e2e_trim.rs` (new) | T-01..T-09, T-13 |

## Known Issues

- `failed to remove` lines name the path but not the OS error (TEST-2026-0017 V-01).
- On `noatime` mounts, "used" falls back to "built", so a switch back to an old configuration may
  recompile the project more often.
- `cargo shared-cache doctor` panics on a closed pipe (`| head`); harmless, older than this release.

## Related Documents

PROP-2026-0016, PLAN-2026-0019,
TEST-2026-0017, [DEMO-2026-0010](../demos/demo-2026-0010-trim.md).

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-12-01 | Claude | Draft, ready to tag |
