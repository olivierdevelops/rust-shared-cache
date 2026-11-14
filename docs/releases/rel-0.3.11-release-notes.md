---
document_id: REL-0.3.11
title: Release Notes — rust-shared-cache v0.3.11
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
  - closure
  - gc
  - doctor
affected_versions:
  from: "0.3.10"
  to: "0.3.11"
version: "0.3.11"
git_tag: v0.3.11
commit_sha: ea105fdb05df592bd299f0c2db12efd9011e9bd4
release_date: 2026-11-14
source_branch: master
previous_version: "0.3.10 (tag v0.3.10)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0008 / PLAN-2026-0012 — closure records store environment variable names only; gc scrubs older records; doctor reports them.
reason: v0.3.4–v0.3.10 stored the plaintext values of variables dependencies read with env!/option_env! in the cache, including secrets; the values were never used.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 12
      roadmap_item_id: RM-006
      relationship: constrains
      contribution: No plaintext environment values in the cache.
      local_ids: [U-01, U-02, U-03]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0002
      document_revision: 2
      scenario_ids: [SC-05]
      relationship: implements
      local_ids: [U-02]
      contribution: gc scrub.
    - document_id: USECASE-2026-0003
      document_revision: 3
      scenario_ids: [SC-06]
      relationship: implements
      local_ids: [U-03]
      contribution: doctor line.
related_documents:
  - PROP-2026-0008
  - PLAN-2026-0012
  - TEST-2026-0007
  - RPT-2026-0018
  - REL-0.3.10
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-14
---

# Release Notes — v0.3.11

> **Status:** Released — annotated tag `v0.3.11` on `ea105fd`
> **Previous:** [REL-0.3.10](rel-0.3.10-release-notes.md) · **Plan:** PLAN-2026-0012
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.11 |
| Git tag | `v0.3.11` (annotated: "Closure records keep environment variable names only; gc scrubs older records") |
| Commit | `ea105fd` |
| Owner approval | PROP-2026-0008 r1, ROADMAP r12 (RM-006), USECASE-2026-0002 r2, USECASE-2026-0003 r3 — 2026-11-14 |
| Key schema | 7 (unchanged; the cache stays warm) |

## Upgrade — run `gc` once

`cargo shared-cache gc` (add `--max-size 0 --older-than-days 0` to evict nothing) removes the plaintext
values v0.3.4–v0.3.10 left in closure records. `cargo shared-cache doctor` shows how many remain.

## Plan

PLAN-2026-0012.

## Project Goals and Roadmap Alignment

RM-006 constrains GOAL-001 (front matter).

## Use-Case Alignment

USECASE-2026-0002 r2 SC-05 (U-02); USECASE-2026-0003 r3 SC-06 (U-03).

## Project Standards Baseline

`docs/standards/index.md` r1; `vhco` not run.

## User Requirements

PROP-2026-0008 UQ-01.

## Added

- **U-02** `gc` prints `closure records: scanned <S>, scrubbed environment values from <W>` and
  rewrites older records with names only (`--dry-run`: `would scrub`, nothing changed).
- **U-03** `doctor` prints `closure records     <S> (<W> still hold environment values — run …)`.

## Changed

- **U-01** closure records store environment variable names only (`value: null`).

## Fixed

PLAN-2026-0010 F-2 / REL-0.3.10 known issue: plaintext environment values at rest in the cache.

## Removed

Nothing.

## Released Updates and Verification

| ID | Update | Verification |
|---|---|---|
| U-01 | names-only records | T-01 (failed on v0.3.10), T-02, T-05 |
| U-02 | `gc` scrub | T-03 |
| U-03 | `doctor` line | T-04 |

## Tests

269 passing (TEST-2026-0007).

## Validation

Substitute contract sync clean; `vhco` not run.

## Measured Results

All-hit rebuild +0.3%, cold miss −0.1% vs v0.3.10 (RPT-2026-0018).

## Incidents

None.

## Troubleshooting

`… N failed` on the `gc` line: a closure record could not be read or rewritten; it is left as it is.
Deleting `<cache>/closures/` entirely is also safe; each crate then recompiles once.

## Release Verification Guide and Demo

`cargo test --release --test e2e_cache gc_scrubs_closure_values`.

## Manual

MAN-2026-0001 *Bounding the cache* (second gc line), *Upgrading to v0.3.11*.

## System

SYS-2026-0001 *Source-closure records* (names only).

## Documentation Impact

README, manual, file layout, TEST-2026-0007, RPT-2026-0018.

## Source Changes

`closure.redact_closure` (`relocate.rs`); `ClosureScrubber` port and `FsClosureStore` impl;
`ScrubReport`; `DoctorReport.closures`; `setup_wrapper.rs`, `setup_cli.rs`, `report_render.rs`.

## Known Issues

Values a crate compiles into its own artifacts, and the `# env-dep:` lines Cargo keeps in `target/`,
are outside the cache and unchanged. Closure records are never deleted (PROP-2026-0008 open question 1).

## Limitations

Linux.

## Follow-up Work

Decide whether `gc` should remove closure records with no remaining entries.

## Related Documents

PROP-2026-0008 ·
TEST-2026-0007 ·
RPT-2026-0018

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-14 | Oliver Luo | Released: tag `v0.3.11` on `ea105fd` (owner: "approved") |
| 1 | 2026-11-14 | Claude | Draft release note |
