---
document_id: REL-0.6.1
title: Release Notes — rust-shared-cache v0.6.1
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
  from: "0.6.0"
  to: "0.6.1"
version: "0.6.1"
git_tag: v0.6.1
commit_sha: 7ef796bfa71a46671f311c4dc8ca2e072f36d7d7
release_date: 2026-12-06
source_branch: master
previous_version: "0.6.0"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0018 Part B / PLAN-2026-0021 — README install and figures, quiet closed pipe, trim failure reasons, doctor access-times line.
reason: The improvement programme approved 2026-12-06 (PROP-2026-0018).
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-007
      relationship: maintains
      contribution: Installable from the README; current figures; clearer diagnostics.
      local_ids: [N-01, N-02]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0005
      document_revision: 1
      scenario_ids: [SC-08]
      relationship: delivers
      local_ids: [U-01]
      contribution: install from the README works.
    - document_id: USECASE-2026-0003
      document_revision: 6
      scenario_ids: [SC-07]
      relationship: delivers
      local_ids: [U-02, U-04]
      contribution: doctor's access-times line; quiet closed pipe.
related_documents: [PROP-2026-0018, PLAN-2026-0021, TEST-2026-0018, DEMO-2026-0011, REL-0.6.0]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-31
---

# Release Notes — v0.6.1

> **Status:** Released: annotated tag `v0.6.1` on `7ef796b`, on the owner's request (2026-12-06). Installed on this machine from the tag with automatic trim on (`cargo-shared-cache` sha256 35a31f5d…, `rust-cache-rustc` 1a37e9fe…). Not pushed.
> **Previous:** [REL-0.6.0](rel-0.6.0-release-notes.md) · **Plan:** PLAN-2026-0021
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.6.1 |
| Git tag | `v0.6.1` (annotated) on `7ef796b` |
| Owner approval | PROP-2026-0018 r2 (Parts A–D), 2026-12-06 |
| Key schema | 7 (unchanged) |

## Upgrade — nothing to do

No change to the cache, its key or what trim removes. `trim --json` gains `failures`; `failed` is unchanged.

## Changed

- **U-01 README:** install from source as written (the crate is not on crates.io); figures re-measured on
  v0.6.1; a comparison with sccache and with one shared `CARGO_TARGET_DIR`.
- **U-02** `cargo shared-cache … | head` ends quietly (exit 141) instead of panicking.
- **U-03** trim names the reason for each path it could not remove (`failed to remove <path>: <reason>`;
  JSON `failures: [{path, error}]`).
- **U-04** `doctor` line `access times`: `updated`, `not updated (noatime) — trim judges use by build time`,
  or `unknown`.

## Tests

325 passed, 0 failed (4 new for v0.6.1, 2 for the INC-2026-0008 fix in v0.6.0). fmt and clippy clean;
`vhco validate` and `vhco sync` green.

## Validation

TEST-2026-0018: T-01..T-09 PASS.

## Measured Results

autobench `rsc-corpus`, 8 projects in 10 checkouts, two runs (one per tool order), busy shared machine:

| Situation | Stock | rust-shared-cache 0.6.1 | sccache 0.17 |
|---|---:|---:|---:|
| Cold | 299 s | 283 s (×1.06) | 407 s (×0.73) |
| After `cargo clean` | 323 s | 134 s (×2.42; runs 2.04 and 2.96) | 123 s (×2.63) |
| New location | 328 s | 139 s (×2.36; runs 1.98 and 2.92) | 418 s (×0.78) |
| Disk, two copies | 9.27 GiB | 6.70 GiB | 10.89 GiB |

trim on v0.6.1: 10/10 scenarios; pyrunctr dry run 41.28 GiB.

## Release Verification Guide and Demo

[DEMO-2026-0011](../demos/demo-2026-0011-v061-diagnostics.md): `doctor | head`, the access-times line, a
refused venv-like directory, trim failure reasons.

## Known Issues

- A partly removed unit is counted as removed in trim's summary (TEST-2026-0018 O-1).
- Linux only (macOS and Windows: PROP-2026-0017, proposed).

## Related Documents

PROP-2026-0018, PLAN-2026-0021,
TEST-2026-0018, [DEMO-2026-0011](../demos/demo-2026-0011-v061-diagnostics.md).

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-12-06 | Claude | Draft, ready to tag |
