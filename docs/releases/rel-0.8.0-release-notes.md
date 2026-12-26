---
document_id: REL-0.8.0
title: Release Notes — rust-shared-cache v0.8.0
document_type: release
status: released
created_date: 2026-12-26
last_updated: 2026-12-26
document_revision: 2
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - invocation
  - cache
affected_versions:
  from: "0.7.0"
  to: "0.8.0"
version: "0.8.0"
git_tag: v0.8.0
commit_sha: a2505d86315afe9334985f124178e7933e2d56fc
release_date: 2026-12-26
source_branch: master
previous_version: "0.7.0"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0020 (C compiled by build scripts, PLAN-2026-0026), PROP-2026-0012 (own crates, PLAN-2026-0025), PROP-2026-0021 (compiles without an output suffix, PLAN-2026-0027).
reason: The owner asked to start phase 3 of PROP-2026-0020 (2026-12-26).
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-011
      relationship: delivers
      contribution: C compiles of build scripts, opt-in.
      local_ids: [A-01]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-010
      relationship: delivers
      contribution: Own crates in non-incremental builds, opt-in.
      local_ids: [A-02]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 9
      scenario_ids: [SC-19, SC-21]
      relationship: delivers
      local_ids: [A-01, A-02]
      contribution: both opt-in journeys.
related_documents: [PROP-2026-0012, PROP-2026-0020, PROP-2026-0021, PLAN-2026-0028, TEST-2026-0023, TEST-2026-0025, TEST-2026-0026, TEST-2026-0027, DEMO-2026-0015, INC-2026-0010, REL-0.7.0]
confidentiality: public
review_cycle: on-release
next_review_date: 2027-01-31
---

# Release Notes — v0.8.0

> **Status:** Released: annotated tag `v0.8.0` on `a2505d8`, on the owner's request (2026-12-26). Published on GitHub from export `a2bcf93`.
> **Previous:** [REL-0.7.0](rel-0.7.0-release-notes.md)
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.8.0 |
| Git tag | `v0.8.0` (annotated) on `a2505d8`; public export `a2bcf93` |
| Published | [GitHub release](https://github.com/olivierdevelops/rust-shared-cache/releases/tag/v0.8.0), run 51958856578: Linux x86_64 (sha256 cbe2a00d…), macOS Apple silicon (70b28b5e…) |
| Owner approval | PROP-2026-0020 r3, PROP-2026-0012 r5, PROP-2026-0021 r1; tag and publication requested 2026-12-26 |
| Key schema | 7 (unchanged) |
| Minimum Rust | 1.89 |

## Upgrade — nothing to do

Both new settings are off unless you set them. Existing cache entries stay valid.

## Added

- **A-01 C and C++ compiled by build scripts (`RUST_CACHE_C=1`).** Unchanged gcc and clang compiles are
  restored in any checkout. The `cc` crate does not know this wrapper yet, so `CC`, `CXX` and
  `CC_KNOWN_WRAPPER_CUSTOM` must be set; see the manual.
- **A-02 Your own crates (`RUST_CACHE_WORKSPACE=1`).** Non-incremental builds restore unchanged workspace
  crates and binaries in the same directory, with the same warnings. From Rust 1.100 that includes
  `cdylib`s and `staticlib`s.

## Tests

371 passed, 0 failed on Linux with each of Rust 1.89, 1.96.0, 1.100.1 and 1.101.0; fmt, clippy, `vhco
validate` and `vhco sync` clean. CI passed on Linux, macOS and Windows on
the released commit (export a2bcf93, run 51958144168).

## Validation

- TEST-2026-0025: C objects, 0 divergences.
- TEST-2026-0023: own crates, 0 divergences; xllm's release
  build saved 47.9% of own-crate time against a 50% target, accepted by the owner.
- TEST-2026-0026: Rust 1.100 and later.

## Measured Results

TEST-2026-0027: ten checkouts, Rust 1.96,
`CARGO_INCREMENTAL=0`, seconds in total.

| Situation | Stock | Defaults | Both settings | sccache 0.21 | sccache, base dirs | kache 2.5.1 |
|---|---:|---:|---:|---:|---:|---:|
| After `cargo clean` | 107 | 59 | 21 | 34 | 32 | 7.2 |
| Second checkout | 108 | 62 | 39 | 84 | 42 | 14 |
| First build | 107 | 107 | 108 | 139 | 126 | 117 |
| Disk, two target directories | 9.27 GiB | 6.70 | 6.56 | 10.25 | 10.05 | 11.55 |

## Release Verification Guide and Demo

[DEMO-2026-0015](../demos/demo-2026-0015-c-and-own-crates.md).

## Known Issues

- C caching needs three environment variables until the `cc` crate lists this wrapper. Its speed has not
  been measured on macOS, and MSVC compiles are not cached.
- `RUST_CACHE_WORKSPACE` does nothing for incremental dev builds, and a second checkout compiles your own
  crates again.
- Windows is not supported yet (PLAN-2026-0023 W-1). Intel Macs are untested.

## Related Documents

PROP-2026-0020,
PROP-2026-0012,
PROP-2026-0021,
PLAN-2026-0028.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-12-26 | Claude | Released; identity, publication and CI on the released commit recorded |
| 1 | 2026-12-26 | Claude | Draft, ready to tag |
